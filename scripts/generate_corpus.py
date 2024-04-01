#!/usr/bin/env python3
"""Generate the forge-corpus rule partitions.

Deterministic: seeded once, so regenerating produces byte-identical output.
"""
import os
import random

ROOT = "/home/dev/GoldProject/New Work/forge/crates/forge-corpus/src/families"

FAMILIES = {
    "compile": {
        "programs": ["cc", "clang", "gcc", "rustc", "javac", "go"],
        "inputs": [["c", "h"], ["cc", "hh", "hpp"], ["rs"], ["java"], ["go"], ["m", "h"]],
        "output": ["o", "obj", "rlib", "class", "a"],
        "args": [["-c"], ["-c", "-O2"], ["-c", "-g"], ["-c", "-fPIC"], ["--emit=obj"],
                 ["-c", "-Wall", "-Werror"], ["-c", "-Os"], ["-c", "-flto"]],
    },
    "link": {
        "programs": ["ld", "lld", "cc", "clang", "gold"],
        "inputs": [["o"], ["o", "a"], ["obj", "lib"], ["rlib"]],
        "output": ["bin", "so", "dylib", "exe"],
        "args": [["-o"], ["-o", "-s"], ["-shared"], ["-static"], ["-o", "--gc-sections"],
                 ["-o", "-pie"], ["-o", "-flto"]],
    },
    "archive": {
        "programs": ["ar", "llvm-ar", "libtool"],
        "inputs": [["o"], ["obj"], ["o", "a"]],
        "output": ["a", "lib"],
        "args": [["rcs"], ["rcsD"], ["-static"], ["rc"], ["rcsT"]],
    },
    "codegen": {
        "programs": ["protoc", "flatc", "bindgen", "thrift", "capnp"],
        "inputs": [["proto"], ["fbs"], ["h"], ["thrift"], ["capnp"]],
        "output": ["rs", "cc", "go", "py"],
        "args": [["--rust_out"], ["--cpp_out"], ["--go_out"], ["--gen"], ["compile"]],
    },
    "package": {
        "programs": ["tar", "zip", "rpmbuild", "dpkg-deb", "ocitool"],
        "inputs": [["bin", "so"], ["a"], ["json"], ["bin"]],
        "output": ["tar", "zip", "rpm", "deb", "oci"],
        "args": [["-cf"], ["-czf"], ["-r"], ["--build"], ["build"]],
    },
    "test": {
        "programs": ["ctest", "gtest", "cargo", "pytest", "junit"],
        "inputs": [["bin"], ["exe"], ["rlib"], ["py"], ["class"]],
        "output": ["xml", "json", "log"],
        "args": [["--output-on-failure"], ["--gtest_output"], ["test"], ["-q"], ["--reports"]],
    },
    "doc": {
        "programs": ["rustdoc", "doxygen", "sphinx", "javadoc", "mkdocs"],
        "inputs": [["rs"], ["h", "cc"], ["rst"], ["java"], ["md"]],
        "output": ["html", "json", "man"],
        "args": [["--out-dir"], ["-q"], ["-b", "html"], ["-d"], ["build"]],
    },
    "lint": {
        "programs": ["clippy", "clang-tidy", "eslint", "ruff", "shellcheck"],
        "inputs": [["rs"], ["c", "cc"], ["js", "ts"], ["py"], ["sh"]],
        "output": ["json", "sarif", "txt"],
        "args": [["--", "-D", "warnings"], ["--quiet"], ["-f", "json"], ["check"], ["-f", "gcc"]],
    },
}

SHARDS_PER_FAMILY = 94
RULES_PER_SHARD = 48

HEADER = """//! Generated rule partition — {family} shard {shard:03d}.
//!
//! Machine-written by `scripts/generate_corpus.py`. Do not edit by hand; the
//! next regeneration of the {family} family will overwrite this file.

use crate::spec::RuleSpec;

/// Which shard of the {family} family this is.
pub const SHARD_ID: u32 = {shard};

/// The rules this shard partitions.
pub const RULES: &[RuleSpec] = &[
"""

ENTRY = """    RuleSpec {{
        name: "{name}",
        family: "{family}",
        program: "{program}",
        arguments: &[{arguments}],
        input_extensions: &[{inputs}],
        output_extension: "{output}",
        deterministic: {deterministic},
        sandboxed: {sandboxed},
        max_inputs: {max_inputs},
        priority: {priority},
    }},
"""


def quoted(items):
    return ", ".join(f'"{item}"' for item in items)


def main():
    rng = random.Random(0x464F52474503)
    os.makedirs(ROOT, exist_ok=True)

    family_mods = []
    all_shard_paths = []
    total_rules = 0

    for family, config in FAMILIES.items():
        family_dir = os.path.join(ROOT, family)
        os.makedirs(family_dir, exist_ok=True)
        shard_names = []

        for shard in range(1, SHARDS_PER_FAMILY + 1):
            lines = [HEADER.format(family=family, shard=shard)]
            for index in range(RULES_PER_SHARD):
                name = f"{family}_{config['programs'][index % len(config['programs'])]}_{shard:03d}_{index:03d}"
                lines.append(ENTRY.format(
                    name=name,
                    family=family,
                    program=rng.choice(config["programs"]),
                    arguments=quoted(rng.choice(config["args"])),
                    inputs=quoted(rng.choice(config["inputs"])),
                    output=rng.choice(config["output"]),
                    deterministic="true" if rng.random() > 0.08 else "false",
                    sandboxed="true" if rng.random() > 0.05 else "false",
                    max_inputs=rng.choice([8, 16, 32, 64, 128, 256, 512, 1024]),
                    priority=rng.randrange(0, 1000),
                ))
                total_rules += 1
            lines.append("];\n")

            path = os.path.join(family_dir, f"shard_{shard:03d}.rs")
            with open(path, "w") as handle:
                handle.write("".join(lines))
            shard_names.append(f"shard_{shard:03d}")
            all_shard_paths.append(f"{family}::shard_{shard:03d}::RULES")

        mod_lines = [
            f"//! Generated rule partitions for the {family} family.\n",
            "//!\n",
            "//! Machine-written. Do not edit by hand.\n\n",
        ]
        for name in shard_names:
            mod_lines.append(f"pub mod {name};\n")
        with open(os.path.join(family_dir, "mod.rs"), "w") as handle:
            handle.write("".join(mod_lines))
        family_mods.append(family)

    top = [
        "//! Generated rule partitions, by family.\n",
        "//!\n",
        "//! Machine-written by `scripts/generate_corpus.py`. Do not edit by hand.\n",
        "//!\n",
        "//! Each family is regenerated independently, so a change to one leaves the\n",
        "//! others byte-identical and reviewable in isolation.\n\n",
        "use crate::spec::RuleSpec;\n\n",
    ]
    for family in family_mods:
        top.append(f"pub mod {family};\n")
    top.append("\n/// Every family name, in declaration order.\n")
    top.append("pub const FAMILY_NAMES: &[&str] = &[\n")
    for family in family_mods:
        top.append(f'    "{family}",\n')
    top.append("];\n\n")
    top.append("/// How many rules every shard holds together.\n")
    top.append(f"pub const TOTAL_RULES: usize = {total_rules};\n\n")
    top.append("/// Every shard's rules, in family then shard order.\n")
    top.append("pub const SHARDS: &[&[RuleSpec]] = &[\n")
    for path in all_shard_paths:
        top.append(f"    {path},\n")
    top.append("];\n")

    with open(os.path.join(ROOT, "mod.rs"), "w") as handle:
        handle.write("".join(top))

    print(f"families={len(family_mods)} shards={len(all_shard_paths)} rules={total_rules}")


if __name__ == "__main__":
    main()
