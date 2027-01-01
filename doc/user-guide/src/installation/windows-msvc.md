# MSVC prerequisites

To compile programs into an exe file, Rust requires a linker, libraries and Windows API import libraries.
For `msvc` targets these can be acquired through Visual Studio.

## Automatic install

If you don't have Visual Studio already installed then [rustup-init] will offer to automatically install the prerequisites.
This works on x64, x86 and ARM64 Windows, and installs the build tools for your
machine's architecture.
Doing so means you can skip the rest of this page. To cross-compile for another
architecture, add its build tools later in Visual Studio Installer > Modify.
However, it installs Visual Studio 2026 Community edition which may not be appropriate for all users.
It is free for individuals, academic and open source use, but not for other uses, such as in proprietary enterprise software.
For CI machines or a smaller install footprint, prefer **Build Tools for Visual Studio** with the
“Desktop development with C++” workload (MSVC + Windows SDK) instead of the full Community IDE.
Users should ask their organisation which edition is right for them.
See [licensing terms][vs licences] for more details.

## WinGet

Alternatively Visual Studio can be installed via the [WinGet] package manager, which should be available by default on recent versions of Windows.
Run the following command in powershell or the command prompt:

```
winget install --id Microsoft.VisualStudio.Community --source winget --force --override "--add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 --add Microsoft.VisualStudio.Component.VC.Tools.ARM64 --add Microsoft.VisualStudio.Component.Windows11SDK.28000 --addProductLang En-us"
```

You can replace "Community" with "BuildTools" in the above command if you already have a Visual Studio license.

### Missing Windows SDK

If after running the above command the Windows 11 SDK is missing then you may need to manually install it, which can also be done via WinGet.
First search for the available versions:

```
winget search --source winget --id Microsoft.WindowsSDK.
```

This should display a table of results. that will look like this:

```
Name                                                       Id                              Version
----------------------------------------------------------------------------------------------------------
Windows Software Development Kit                           Microsoft.WindowsSDK.10.0.22000 10.0.22000.832
Windows Software Development Kit - Windows 10.0.22621.2428 Microsoft.WindowsSDK.10.0.22621 10.0.22621.2428
Windows Software Development Kit - Windows 10.0.26100.4188 Microsoft.WindowsSDK.10.0.26100 10.0.26100.4188
```

Pick the `Id` with the latest version and install that via `winget install`.
For example, for the output above, we would install
`Microsoft.WindowsSDK.10.0.26100` by running:

```
winget install --source winget --id Microsoft.WindowsSDK.10.0.26100
```

[WinGet]: https://learn.microsoft.com/en-us/windows/package-manager/winget/

## Manual install

[Download Visual Studio][vs downloads].
Rust supports Visual Studio 2017 or later. For new projects, the latest supported version (currently Visual Studio 2026) is recommended.
You can opt to download only the Build Tools for Visual Studio, which does not include the IDE.
However this requires you already have a license to the Community, Professional or Enterprise edition.

Once you've downloaded and started the installer, the easiest way to get everything installed is to select "Desktop Development with C++".
This will include the necessary components.
On the "Language Packs" tab, make sure the English language pack is installed in addition to your preferred language.

If you want more details on the installation process or want to further customize the install then follow the walkthrough below.
Otherwise complete the Visual Studio install and continue with installing Rust.

## Walkthrough: Installing Visual Studio

This walkthrough uses the Community edition of Visual Studio 2022, but Visual Studio 2026 and the Professional, Enterprise, and Build Tools editions all work the same way.

The installer will start by linking to the [license][vs licences] and for your edition of Visual Studio and then preparing the installer.

![Accept the license](images/step1.png)
![Installing the installer](images/step2.png)

Once this finishes, you can then select the components to be installed.
Here we use the "Workload" tab to select the "Desktop Development with C++" workload.
This will includes all needed components for Rust:
![Select the C++ Workload](images/step3.png)

### Installing only the required components (optional)

If you'd like a more minimal install (and won't be doing C++ development) then you can use the "Individual Components" tab to select just the essentials, which are:

- MSVC Build Tools for your machines architecture, e.g. in Visual Studio 2022:
  - For x64/x86: MSVC v143 - VS 2022 C++ x64/x86 build tools (Latest)
  - For ARM64: MSVC v143 - VS 2022 C++ ARM64/ARM64EC build tools (Latest)
- Windows 11 SDK
  - Note that the specific version of the Windows SDK doesn't matter for pure Rust code, but if using C++ as well you'll likely want either the latest or whichever version is required by the C++ project (or both).

![Select the latest MSVC component](images/component-msvc.png)
![Select the Windows 11 SDK component](images/component-sdk.png)

### Adding Language Packs (optional)

After choosing the components, you may also want to select the language packs to install.
Switch to the "Language Packs" tab and add the languages.
It is recommended that you add the English language pack in addition to your preferred language.
This will provide English language error messages, which may help when reporting errors.

![Add the English language](images/step4.png)

### Completing the install

Finally click the install button and wait for everything to be installed.

![Wait for the install to complete](images/step5.png)

Once finished, you can continue on to installing Rust.

[rustup-init]: https://rustup.rs
[vs downloads]: https://visualstudio.microsoft.com/downloads/
[vs licences]: https://visualstudio.microsoft.com/license-terms/
