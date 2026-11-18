// Imports from the engine's JS host (module "locus_host"), and the RHI host callbacks built on them.
package web

import "../../core/abi"
import "../../core/rhi"

foreign import host "locus_host"

@(default_calling_convention = "contextless")
foreign host {
	// Called on every RHI device phase change (value of abi.Gpu_Phase).
	gpu_phase_changed :: proc(phase: u32) ---
	// Reports an engine or GPU error to the host, which surfaces it on the main thread.
	report_error :: proc(message: string) ---
}

// rhi.Phase -> the ABI value the host sees; rhi stays independent of the shared-memory ABI.
PHASE_TO_ABI :: [rhi.Phase]abi.Gpu_Phase {
	.Idle               = .Idle,
	.Requesting_Adapter = .Requesting_Adapter,
	.Requesting_Device  = .Requesting_Device,
	.Ready              = .Ready,
	.Failed             = .Failed,
}

RHI_HOST :: rhi.Host {
	phase_changed = proc "contextless" (phase: rhi.Phase) { table := PHASE_TO_ABI; gpu_phase_changed(u32(table[phase])) },
	error         = proc "contextless" (message: string) { report_error(message) },
}
