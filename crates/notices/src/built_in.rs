//! What is in a program besides its crates, or in a crate whose files do not say so, and how it is found out that V8 has
//! something in it that nobody has written down here.

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use object::read::archive::ArchiveFile;
use object::{Object, ObjectSymbol};

pub struct Part {
    /// The crate or the system that brings it.
    pub by: &'static str,
    pub name: &'static str,
    pub whose: &'static str,
    pub license: &'static str,
    /// What it is known by in V8: how the names of its directories, its functions and its owners begin.
    marks: &'static [&'static str],
}

const LLVM: &str = "Apache-2.0 WITH LLVM-exception";

/// Whose V8's parts are is from the repository v8/v8 at the tag 15.8.62.23, which is in the crate v8 158.1.0: from `LICENSE*`,
/// `third_party/*/LICENSE` and the heads of files in `src`. For those that it takes from elsewhere it is from the licence in
/// their own repositories: unicode-org/icu (release-78.1), abseil/abseil-cpp, google/highway, simdutf/simdutf,
/// fastfloat/fast_float, jk-jeon/dragonbox, llvm/llvm-project, golang/go.
/// The Rust in V8, `temporal_capi` and what that needs, comes as crates.
pub const BUILT_IN: &[Part] = &[
    Part {
        by: "v8",
        name: "V8",
        whose: "Copyright 2014, the V8 project authors. Copyright 2006-2011, the V8 project authors",
        license: "BSD-3-Clause",
        marks: &[
            "the V8 project",
            "The Chromium Authors",
            "v8",
            "_v8",
            "V8_",
            "src",
            "..",
            "include",
            "build",
            "inspector",
            "metagen",
            "torque-generated",
            "builtins-generated",
            "libplatform",
            "cppgc",
            "_cppgc",
            "heap",
            "unibrow",
            "disasm",
            "Builtins_",
            "_As_",
            "PushAllRegistersAndIterateStack",
        ],
    },
    Part {
        by: "v8",
        name: "the bindings of V8",
        whose: "Copyright 2019-2021 the Deno authors",
        license: "MIT",
        marks: &[
            "the Deno authors",
            "deno_inspector",
            "crdtp__",
            "Custom",
            "External",
            "OwnedNotification",
            "Rust",
            "rust_allocator_internal",
            "UnprotectedDefaultPlatform",
            "SerializeInternalFields",
            "DeserializeInternalFields",
            "array_iterate_trampoline",
            "deserialized_data",
        ],
    },
    Part {
        by: "v8",
        name: "V8's inspector",
        whose: "Copyright (C) 2008 Apple Inc. Copyright (C) 2010-2012 Google Inc.",
        license: "BSD-3-Clause",
        marks: &["Apple Inc", "Google Inc"],
    },
    Part {
        by: "v8",
        name: "V8's SHA-256",
        whose: "Copyright 2013 Google Inc.",
        license: "Apache-2.0",
        marks: &[],
    },
    Part {
        by: "v8",
        name: "inspector_protocol",
        whose: "Copyright 2016 The Chromium Authors",
        license: "BSD-3-Clause",
        marks: &["inspector_protocol"],
    },
    Part {
        by: "v8",
        name: "Strongtalk's assembler",
        whose: "Copyright (c) 1994-2006 Sun Microsystems Inc.",
        license: "BSD-3-Clause",
        marks: &["Sun Microsystems Inc."],
    },
    Part {
        by: "v8",
        name: "fdlibm",
        whose: "Copyright (C) 1993-2004 by Sun Microsystems, Inc. All rights reserved.",
        license: "SunPro",
        marks: &["by Sun Microsystems, Inc."],
    },
    Part {
        by: "v8",
        name: "V8's large numbers, after those of Go and Dart",
        whose: "Copyright 2009 The Go Authors. Copyright (c) 2014 the Dart project authors.",
        license: "BSD-3-Clause",
        marks: &["The Go Authors", "the Dart project authors"],
    },
    Part {
        by: "v8",
        name: "xsum",
        whose: "Copyright 2015, 2018, 2021 Radford M. Neal",
        license: "MIT",
        marks: &["Radford M. Neal"],
    },
    Part {
        by: "v8",
        name: "V8's sorting of arrays, after that of Python",
        whose: "Copyright (c) 2001, 2002, 2003, 2004, 2005, 2006, 2007, 2008, 2009, 2010, 2011, 2012, 2013, 2014, 2015, 2016, \
                2017, 2018 Python Software Foundation; All Rights Reserved. It was changed: written anew in Torque, for V8",
        license: "Python-2.0",
        marks: &[],
    },
    Part {
        by: "v8",
        name: "SipHash",
        whose: "Copyright (c) 2016 Jean-Philippe Aumasson",
        license: "CC0-1.0",
        marks: &["siphash", "halfsiphash"],
    },
    Part {
        by: "v8",
        name: "rapidhash",
        whose: "Copyright (C) 2024 Nicolas De Carli. Based on 'wyhash', by Wang Yi",
        license: "BSD-2-Clause",
        marks: &["rapidhash"],
    },
    Part {
        by: "v8",
        name: "the UTF-8 decoder",
        whose: "Copyright (c) 2008-2009 Bjoern Hoehrmann",
        license: "MIT",
        marks: &[
            "utf8-decoder",
            "Utf8DfaDecoder",
            "GeneralizedUtf8DfaDecoder",
        ],
    },
    Part {
        by: "v8",
        name: "the header of Valgrind",
        whose: "",
        license: "Valgrind",
        marks: &["valgrind"],
    },
    Part {
        by: "v8",
        name: "ICU",
        whose: "",
        license: "ICU-78",
        marks: &["icu", "unicode", "CReg", "CollatorSpec", "UCaseMap"],
    },
    Part {
        by: "v8",
        name: "Abseil",
        whose: "Copyright 2017 The Abseil Authors",
        license: "Apache-2.0",
        marks: &["absl", "Absl"],
    },
    Part {
        by: "v8",
        name: "Highway",
        whose: "Copyright 2020 Google LLC",
        license: "Apache-2.0",
        marks: &["hwy"],
    },
    Part {
        by: "v8",
        name: "simdutf",
        whose: "Copyright 2020 The simdutf authors",
        license: "Apache-2.0",
        marks: &["simdutf"],
    },
    Part {
        by: "v8",
        name: "fast_float",
        whose: "Copyright (c) 2021 The fast_float authors",
        license: "MIT",
        marks: &["fast_float"],
    },
    Part {
        by: "v8",
        name: "FP16",
        whose: "Copyright (c) 2017 Facebook Inc. Copyright (c) 2017 Georgia Institute of Technology. Copyright 2019 Google LLC",
        license: "MIT",
        marks: &["fp16"],
    },
    Part {
        by: "v8",
        name: "Dragonbox",
        whose: "Copyright 2020-2025 Junekey Jeon",
        license: LLVM,
        marks: &["dragonbox", "jkj"],
    },
    Part {
        by: "v8",
        name: "V8's libc++, libc++abi and llvm-libc",
        whose: "Copyright (c) the LLVM Project",
        license: LLVM,
        marks: &[
            "std",
            "__cxxabi",
            "__cxa",
            "__gxx_personality",
            "__clang_call_terminate",
            "__dynamic_cast",
            "__abort_message",
            "DW.ref.__gxx_personality_v0",
            "llvm-libc",
            "__llvm_libc",
        ],
    },
    Part {
        by: "v8",
        name: "Ryu, in V8's libc++",
        whose: "Copyright 2018 Ulf Adams. Copyright (c) Microsoft Corporation",
        license: "BSL-1.0",
        marks: &[],
    },
    Part {
        by: "android",
        name: "libc++, libc++abi, libunwind and compiler-rt",
        whose: "Copyright (c) the LLVM Project",
        license: LLVM,
        marks: &[],
    },
    Part {
        by: "windows",
        name: "compiler-rt",
        whose: "Copyright (c) the LLVM Project",
        license: LLVM,
        marks: &[],
    },
];

/// The licences that are nowhere in the general form, as they are found there.
pub const TEXTS: [(&str, &str); 2] = [
    ("ICU-78", include_str!("../texts/icu.txt")),
    ("Valgrind", include_str!("../texts/valgrind.txt")),
];

/// What V8's files name and needs no notice here.
const ELSEWHERE: &[&str] = &[
    // Comes as crates: temporal_capi, with what Diplomat makes for it, and Rust's own library.
    "temporal",
    "_flush",
    "_grow",
    "build_rust_std",
    // Only for debugging, for tests, or for another way to build it, and nothing of them is in the library.
    "disarm",
    "fadec",
    "partition_alloc",
    "perfetto",
    "protos",
    "testing",
    "vtune",
    "wasm-api",
    "Andreas Rossberg",
    "zlib",
    // Only for other machines.
    "starboard",
    "The Regents of the University of California",
];

fn is_known(name: &str) -> bool {
    let marks = BUILT_IN.iter().flat_map(|part| part.marks);
    marks.chain(ELSEWHERE).any(|mark| name.starts_with(mark))
}

/// What is in V8 and not above. `source` is the directory of the crate, `library` what was built of
/// it; none for Windows, where names are made in another way: there only the files are looked at.
pub fn strangers(
    source: &Path,
    library: Option<&Path>,
) -> Result<BTreeSet<String>, Box<dyn Error>> {
    let mut found = named_by_files(source)?;
    if let Some(library) = library {
        let library =
            fs::read(library).map_err(|error| format!("{}: {error}", library.display()))?;
        found.extend(named_by_symbols(&library)?);
    }
    found.retain(|name| !is_known(name));
    Ok(found)
}

/// Where V8's files include from, and who owns them.
fn named_by_files(source: &Path) -> Result<BTreeSet<String>, Box<dyn Error>> {
    let mut left: Vec<PathBuf> = ["v8/src", "v8/include", "src"]
        .map(|directory| source.join(directory))
        .into();
    let mut found = BTreeSet::new();
    while let Some(path) = left.pop() {
        if path.is_dir() {
            for entry in fs::read_dir(&path)? {
                left.push(entry?.path());
            }
            continue;
        }
        for line in String::from_utf8_lossy(&fs::read(&path)?).lines() {
            found.extend(owner(line).or_else(|| included(line)).map(str::to_owned));
        }
    }
    Ok(found)
}

/// `Google Inc.` of `// Copyright (C) 2010-2012 Google Inc.`
fn owner(line: &str) -> Option<&str> {
    let (_, after) = line.split_once("opyright")?;
    let after = after
        .trim_start()
        .trim_start_matches(['(', ')', 'c', 'C', ' ']);
    let owner = after.trim_start_matches(|c: char| c.is_ascii_digit() || " ,-".contains(c));
    let has_year = after.starts_with(|c: char| c.is_ascii_digit());
    (has_year && !owner.is_empty()).then_some(owner)
}

/// `fp16` of `#include "third_party/fp16/src/include/fp16.h"`
fn included(line: &str) -> Option<&str> {
    let path = line.trim_start().strip_prefix("#include \"")?;
    let path = path.trim_start_matches("third_party/");
    path.split_once('/').map(|(first, _)| first)
}

/// The outermost names of what a library has for others.
fn named_by_symbols(library: &[u8]) -> Result<BTreeSet<String>, Box<dyn Error>> {
    let mut found = BTreeSet::new();
    for member in ArchiveFile::parse(library)?.members() {
        let member = member?;
        let file = object::File::parse(member.data(library)?)?;
        let symbols = file.symbols().filter(|symbol| symbol.is_definition());
        for symbol in symbols.filter(|symbol| symbol.is_global()) {
            found.insert(outermost(symbol.name()?).to_owned());
        }
    }
    Ok(found)
}

/// `absl` of `_ZN4absl5MutexC1Ev`, by the rules of Itanium's C++, and all of a name of C.
fn outermost(symbol: &str) -> &str {
    let Some(mut rest) = symbol.strip_prefix("_Z") else {
        return in_icu(symbol).unwrap_or(symbol);
    };
    // A way into a function by another base of its class says first how far that is.
    if rest.starts_with("Th") || rest.starts_with("Tv") || rest.starts_with("Tc") {
        rest = rest.find("_N").map_or(rest, |at| &rest[at + 1..]);
    }
    // Tables, types and guards of something.
    for of in ["GV", "GR", "TV", "TT", "TI", "TS", "TW", "TH", "TAXtl"] {
        rest = rest.strip_prefix(of).unwrap_or(rest);
    }
    loop {
        rest = rest.trim_start_matches(|c: char| c != 'S' && !c.is_ascii_digit());
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let Ok(length) = rest[..digits].parse::<usize>() else {
            // The short names are all of the standard library.
            return "std";
        };
        let name;
        (name, rest) = rest[digits..].split_at(length.min(rest.len() - digits));
        if name != "_GLOBAL__N_1" {
            return in_icu(name).unwrap_or(name);
        }
    }
}

/// ICU puts its version behind the names of its functions.
fn in_icu(name: &str) -> Option<&'static str> {
    let (_, version) = name.rsplit_once('_')?;
    (version.len() == 2 && version.bytes().all(|c| c.is_ascii_digit())).then_some("icu")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_nobody_wrote_down_is_found() {
        let source = tempfile::tempdir().unwrap();
        for directory in ["v8/src", "v8/include", "src"] {
            fs::create_dir_all(source.path().join(directory)).unwrap();
        }
        let file = "// Copyright 2030 Somebody Else\n#include \"third_party/novelty/a.h\"\n#include \"src/base/b.h\"\n";
        fs::write(source.path().join("v8/src/a.cc"), file).unwrap();
        let found = strangers(source.path(), None).unwrap();
        assert_eq!(Vec::from_iter(found), ["Somebody Else", "novelty"]);
    }

    #[test]
    fn a_name_tells_whose_it_is() {
        for (symbol, whose) in [
            ("_ZN4absl5MutexC1Ev", "absl"),
            ("_ZTVN6icu_7810UnicodeSetE", "icu"),
            ("_ZThn16_N4heap4base5StackD0Ev", "heap"),
            ("_ZN12_GLOBAL__N_13abc1fEv", "abc"),
            ("_ZNSt4__Cr6vectorIiEC1Ev", "std"),
            ("_Z11halfsiphashjPKh", "halfsiphash"),
            ("ucnv_open_78", "icu"),
            ("inflate", "inflate"),
        ] {
            assert_eq!(outermost(symbol), whose);
        }
        assert_eq!(
            owner(" * Copyright (C) 2010-2012 Google Inc."),
            Some("Google Inc.")
        );
        assert_eq!(owner("// the above copyright notice"), None);
        assert_eq!(
            included("#include \"third_party/fp16/src/fp16.h\""),
            Some("fp16")
        );
    }
}
