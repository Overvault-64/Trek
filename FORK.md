# Trek fork

A staging fork of [Trek](https://github.com/dokyit/Trek): it holds fixes and options meant for upstream, and drops each one once upstream has it.

## Changes

Each on its own branch, not yet offered upstream:

- `inbox-off`: the Inbox can be turned off (Settings › General › Inbox), leaving every thread in its project.
- `empty-projects`: a switch hides the projects added by hand while none of their threads is live.
- `deleted-imports`: a thread imported from another agent, once deleted, leaves Trek for good, and no import brings it back.
- `title-bar-click`: on Windows, a click on the title bar no longer leaves a text selection following the pointer.
- `selectable-user-messages`: the user's own messages can be selected, as the answers can.
- `right-click-menu`, on `selectable-user-messages`: the right button in the conversation offers Copy on a selection and Copy link on a link, which it no longer opens.
- `composer-lists`: the composer carries a `-`, `1.`, checklist or `>` line on to the next.
- `main-window-title`: the main window is named Trek on the taskbar.
- `return-from-settings`: leaving Settings returns to the thread or draft it was opened from.
- `cmd-test-any-language`: a test of how cmd shims pass arguments passes on a Windows in any language.
- `new-thread-folds`: a project header's "New thread here" no longer folds the project.
- `full-output-crash`: on Windows, "Full output" on a background command no longer crashes Trek.

## Branches

- `main` mirrors upstream.
- Each change has its own branch off `main`, for its pull request.
- `overvault` merges them all with this file, for the build in daily use.

## Build on Windows

Needs rustup and the MSVC toolchain set up in the user's Cargo configuration. The rest is excluded from git, so a new clone needs it again.

Portable tools, in `.tools/`:

- `cmake`: the Windows x64 zip from Kitware's releases;
- `ninja`: `ninja.exe` from its GitHub releases;
- `libclang`: `libclang.dll` from the `libclang` Python package;
- `pwsh`: the PowerShell 7 x64 zip from Microsoft's GitHub releases.

`.cargo/config.toml`, which points Cargo at them. The `CMAKE_*` paths are absolute, with forward slashes: whisper-rs-sys passes them to CMake as defines, where a backslash is an escape.

```toml
[env]
LIBCLANG_PATH = { value = ".tools/libclang", relative = true }
CMAKE = { value = ".tools/cmake/bin/cmake.exe", relative = true }
CMAKE_GENERATOR = "Ninja"
CMAKE_BUILD_TYPE = "Release"
CMAKE_CXX_FLAGS = "/utf-8 /EHsc"
CMAKE_MAKE_PROGRAM = "<clone>/.tools/ninja/ninja.exe"
CMAKE_MT = "<Windows SDK>/bin/<version>/x64/mt.exe"
CMAKE_RC_COMPILER = "<Windows SDK>/bin/<version>/x64/rc.exe"
```

Try a change on a throwaway data folder with the mock agent, from the repository root:

```sh
.tools/pwsh/pwsh.exe .agents/skills/verify-trek/scripts/trek-dev.ps1 start
```

## Install in the public Trek's place

Turn off Trek's automatic updates first (Settings › Updates): a public release would overwrite the fork. Then, from the repository root:

```sh
cargo build --release --locked -p trek-app -p trek-mcp -p trek-update
.tools/pwsh/pwsh.exe -ExecutionPolicy Bypass -File .tools/install.ps1
```

`.tools/install.ps1` is excluded from git too. It:

1. waits for Trek to be quit from its tray icon;
2. keeps Trek's data and executables in `%LOCALAPPDATA%\Programs\Trek-previous`, sending the copy already there to the Recycle Bin;
3. puts the three built executables in `%LOCALAPPDATA%\Programs\Trek`, putting the old ones back if that fails;
4. starts Trek.
