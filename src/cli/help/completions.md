Tab completion scripts can be generated for a variety of common shells with `rustup completions`. The script is output on `stdout`, allowing one to redirect the output to the file of their choosing.

Where you place the file will depend on which shell, and which operating system you are using. Your particular configuration may also determine where these scripts need to be placed. After the installation, you may need to reload your shell profile for the changes to take effect. Depending on your shell, this may require you to either `source` the corresponding file, or log out and log back in to your shell session.

## Bash

Completion files are commonly stored in `/etc/bash_completion.d/` for system-wide commands, but can be stored in `~/.local/share/bash-completion/completions` for user-specific commands. Run the command:

```bash
mkdir -p ~/.local/share/bash-completion/completions
rustup completions bash > ~/.local/share/bash-completion/completions/rustup
```

## Fish

Fish maintain their own rustup completions since v3.1b1 (from 2019).

If you are using an older version, you can still install the completions manually:

```bash
mkdir -p ~/.config/fish/completions
rustup completions fish > ~/.config/fish/completions/rustup.fish
```

## Xonsh

In Xonsh you can reuse Fish completion by installing `xontrib-fish-completer`.

## Zsh

ZSH completions are commonly stored in any directory listed in your `$fpath` variable. To use these completions, you must either add the generated script to one of those directories, or add your own to this list.

Adding a custom directory is often the safest bet if you are unsure of which directory to use. First create the directory; for this example we'll create a hidden directory inside our `$HOME` directory, then register it in `.zshrc` just before `compinit`:

```bash
mkdir ~/.zfunc
fpath+=~/.zfunc
```

Now you can install the completions script using the following command:

```bash
rustup completions zsh > ~/.zfunc/_rustup
```

## PowerShell

The powershell completion scripts require PowerShell v5.0+ (which comes with Windows 10, but can be downloaded separately for windows 7 or 8.1).

The easiest way to install the completions is to append the script to your `PROFILE`:

```powershell
rustup completions powershell >> $PROFILE.CurrentUserCurrentHost
```

Alternatively, you can save the completions into a separate file and source it inside the `PROFILE`.

## Cargo

Rustup can also generate a completion script for `cargo`. The script output by `rustup` will source the completion script distributed with your default toolchain. Below are examples for the currently supported shells:

```bash
# Bash
rustup completions bash cargo >> ~/.local/share/bash-completion/completions/cargo

# Zsh
rustup completions zsh cargo > ~/.zfunc/_cargo
```

## Custom locations

Alternatively, you could save these files to the place of your choosing, such as a custom directory inside your `$HOME`. Doing so will require you to add the proper directives, such as `source`ing inside your login script. Consult your shells documentation for how to add such directives.
