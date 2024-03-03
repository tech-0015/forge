# The build language

A build file declares targets. It is deliberately not a programming language:
there are no variables, no includes, no conditionals and no expressions, because
each of those is a way for two evaluations of the same file to disagree about
what it means.

## Grammar

```
file      := block*
block     := 'target' STRING '{' attribute* '}'
attribute := IDENT '=' value
value     := STRING | '[' (STRING (',' STRING)* ','?)? ']'
```

Comments run from `#` to the end of the line. A trailing comma in a list is
allowed, because a list edited a line at a time reads better that way.

Strings are double-quoted and support four escapes: `\n`, `\t`, `\\` and `\"`.
Anything else after a backslash is an error rather than a silently accepted
literal. A string may not span a line.

## Example

```
# lib/BUILD

target "util" {
    rule = "cc_library"
    srcs = ["util.c", "util.h"]
}

target "strings" {
    rule = "cc_library"
    srcs = ["strings.c"]
    deps = ["//lib:util"]
    args = ["-O2", "-Wall"]
}
```

## Attributes

| Attribute | Type | Meaning |
| --- | --- | --- |
| `rule` | string | Required. The rule producing this target. Becomes the action's program. |
| `srcs` | list | Input files, relative to the declaring package. |
| `deps` | list | Other targets, written `//package:name`. Each contributes its output as an input. |
| `args` | list | Extra arguments, appended to the command after the inputs. |

An attribute set twice in one block is an error, not a last-one-wins. A block
with no `rule` fails at resolution, not at parse: the file is syntactically fine
and semantically incomplete, and those deserve different messages.

A lone string is accepted where a list is expected and reads as a list of one,
so `deps = "//lib:util"` and `deps = ["//lib:util"]` mean the same thing.

## Target names

A target is named `//package/path:name`. The package may be empty, so `//:root`
names a target at the workspace root.

Names are compared and sorted as text, which is why the parse is strict — two
spellings of one target would otherwise be two targets. A package that escapes
the workspace root is rejected, and a target name may not contain `/` or `:`.

Sorting is by package, then by name, so `//:root` sorts before `//app:a`, which
sorts before `//lib:a`, which sorts before `//lib:b`.

## Outputs

Every target produces exactly one file, at a path derived from its name:

```
//app:bin      ->  forge-out/app/bin
//lib/util:s   ->  forge-out/lib/util/s
//:root        ->  forge-out/root
```

This is a pure function of the name. A caller can work out where a build will
put something without resolving anything, and two targets can never contend for
one path because two targets can never share a name.

## What resolution rejects

- A `deps` entry naming a target nobody declares — reported as `not_found`.
- The same fully-qualified target declared in two files — `conflict`.
- A block with no `rule`, or an empty one — `invalid_input`.
- A `srcs` entry that escapes the workspace root — `invalid_input`.

A dependency cycle is *not* rejected at resolution. It resolves into a graph
that cannot be ordered, and the failure surfaces when the graph is ordered or a
runner is built from it. That split is deliberate: resolution answers what the
targets are, and ordering answers whether they can be built.
