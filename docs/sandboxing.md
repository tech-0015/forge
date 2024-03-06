# Sandboxing

Hermeticity is the promise that an action's result depends on its declared
inputs and nothing else. `forge-sandbox` is where that promise is written down
as values that can be checked and digested without touching a filesystem.

Nothing in the crate creates a directory. The rules are decided here; a
materializer applies them.

## The environment

Inheriting the caller's environment is the most common way a build stops being
reproducible. A variable that happens to be set on one machine changes what a
compiler does on that machine only, and nothing in the build description records
that it happened.

So nothing is inherited by default. An `EnvPolicy` either:

- **fixes** a variable to a value, which is used whether or not the ambient
  environment sets it; or
- **passes** a variable **through**, copying the ambient value if one is set.

Anything the policy does not mention is dropped.

A passed-through variable that is unset ambiently stays absent rather than
becoming an empty string. Those are different to a program that checks whether a
variable is set, and collapsing them would be a silent behaviour change.

Fixing a name that was passed through replaces the rule, and vice versa — a
variable has one rule, never two.

## The layout

A `Layout` maps sandbox-relative paths to the content staged there. The
interesting rule is that a path cannot be both a file and a directory:

> If `lib/util` holds bytes, `lib/util/extra` cannot.

A spec asking for both describes a tree nobody can create. Catching it here makes
the failure a rejected spec rather than a half-built sandbox with no clear way
back.

Prefix checks land on component boundaries, so `lib/util` and `lib/utility` are
unrelated paths and both may be staged.

`directories()` reports the directories the staged files imply, ascending — what
would have to be created before any file could be written.

## The spec

A `SandboxSpec` is the complete description of one run: the command, the staged
input tree, the declared outputs, the working directory, and the environment
rules. It is a value, so it compares, digests into a cache key, and validates
without a filesystem.

Two rejections matter:

- A declared output may not also be a staged input. An action that overwrites its
  own input is not reproducible, because the second run does not start where the
  first one did.
- The working directory may not be a staged file.

Every field participates in `SandboxSpec::digest`, so a spec differing in any way
a command could observe gets a different address. That includes the working
directory and the presence or absence of one, which is why the digest absorbs a
discriminant rather than skipping the field when it is unset.

## What is not modelled

Process isolation, mount namespaces, user mapping and resource limits are all
outside this crate. It describes what an action may see, not how a host enforces
it. That split keeps the rules testable in-process, and it means a host that
enforces them differently — a container, a remote worker, a plain directory —
can share the same specs and the same cache keys.
