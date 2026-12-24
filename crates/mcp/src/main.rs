//! The MCP server: an agent's way to a running engine, over stdio.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use image::{ImageFormat, ImageReader};
use locus_protocol::{Command, Reply};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, JsonObject,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ErrorData, ServerHandler, ServiceExt};
use serde_json::{Value, json};
use tokio::signal::unix::{SignalKind, signal};

use locus_mcp::command::absolute;
use locus_mcp::engine::{Engines, private_file};
use locus_mcp::tools;

/// The longest edge of a picture sent to the agent; larger ones are shrunk, the file keeps its size.
const MAX_EDGE: u32 = 1568;

/// What an agent reads before its first call.
const INSTRUCTIONS: &str = "Inspect, edit and playtest a running locus3d engine. With one engine running it is \
used; otherwise see engine_list, engine_connect and engine_start.
- Look before you act: status, then query (or look for what is in view, cast to measure, types for component names).
- Make related edits in one batch: all or nothing, and one undo.
- Playtest: play, pause, hold the keys, step some ticks, check with look, query or screenshot, then stop (which puts \
the scene back). pause, hold and step give the same result every time.
- After writing a script or an odd result, call scripts for the state and last error of each, connections for signals that go nowhere, and read engine_log.";

struct Server {
    tools: Vec<Tool>,
    engines: Arc<Engines>,
}

fn picture(path: &Path) -> Result<ContentBlock, String> {
    let mut image = ImageReader::open(path)
        .map_err(|error| error.to_string())?
        .with_guessed_format()
        .map_err(|error| error.to_string())?
        .decode()
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if image.width().max(image.height()) > MAX_EDGE {
        image = image.thumbnail(MAX_EDGE, MAX_EDGE);
    }
    let mut png = Cursor::new(Vec::new());
    image
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|error| error.to_string())?;
    Ok(ContentBlock::image(
        STANDARD.encode(png.into_inner()),
        "image/png",
    ))
}

fn command(
    engines: &Engines,
    tool: &Tool,
    mut arguments: JsonObject,
) -> Result<CallToolResult, String> {
    if tool.name == tools::SCREENSHOT && arguments.get("path").is_none_or(Value::is_null) {
        arguments.insert("path".into(), json!(private_file("shot", "png")?));
    }
    arguments.insert("do".into(), json!(tool.name));
    let command: Command = serde_json::from_value(arguments.into()).map_err(|error| {
        format!(
            "bad arguments for {}: {error}. Expected: {}",
            tool.name,
            Value::from((*tool.input_schema).clone())
        )
    })?;
    // Made absolute here too, to read the picture from where the engine wrote it.
    let command = absolute(command)?;
    let shot: Option<PathBuf> = match &command {
        Command::Screenshot { path, .. } => Some(path.clone()),
        _ => None,
    };
    let reply = engines.send(command)?;
    let shot = shot.or_else(|| match &reply {
        Reply::Picture(path) => Some(path.clone()),
        _ => None,
    });
    let mut reply = json!(reply);
    let Some(path) = shot else {
        return Ok(CallToolResult::structured(reply));
    };
    reply["path"] = json!(path);
    let mut result = CallToolResult::structured(reply);
    result.content.push(picture(&path)?);
    Ok(result)
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.tools.clone()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let Some(tool) = self.tools.iter().find(|tool| tool.name == request.name) else {
            let message = format!("there is no tool {}", request.name);
            return Err(ErrorData::invalid_params(message, None));
        };
        let (tool, engines) = (tool.clone(), self.engines.clone());
        let arguments = request.arguments.unwrap_or_default();
        // The engine's client blocks.
        let done = tokio::task::spawn_blocking(move || {
            match tools::ENGINE_TOOLS
                .iter()
                .find(|(name, ..)| tool.name == *name)
            {
                Some((.., run)) => run(&engines, &arguments).map(CallToolResult::structured),
                None => command(&engines, &tool, arguments),
            }
        })
        .await
        .map_err(|error| ErrorData::internal_error(error.to_string(), None))?;
        Ok(done
            .unwrap_or_else(|message| CallToolResult::error(vec![ContentBlock::text(message)]))
            .into())
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let engines = Arc::new(Engines::default());
    let server = Server {
        tools: tools::all(),
        engines: engines.clone(),
    };
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let served = async {
        let service = server.serve(rmcp::transport::stdio()).await?;
        service.waiting().await?;
        Ok::<_, Box<dyn std::error::Error>>(())
    };
    let ended = tokio::select! {
        ended = served => ended,
        _ = interrupt.recv() => Ok(()),
        _ = terminate.recv() => Ok(()),
    };
    engines.shutdown();
    if let Err(error) = ended {
        eprintln!("locus-mcp: {error}");
        std::process::exit(1);
    }
    // Not a return: a call still waiting for a frozen engine would keep the runtime alive.
    std::process::exit(0);
}
