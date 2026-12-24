# Installing Roomier

Download from the [releases page](https://github.com/fabwaseem/roomier/releases) only. The files are not signed, because signing certificates cost money every year and this project has no income. Windows therefore warns you. Check the file first, then decide.

## Check your download

`SHA256SUMS.txt` on the release page lists the checksum of the installer. Yours must be the same. In PowerShell:

```powershell
Get-FileHash .\Roomier_0.1.0_x64-setup.exe
```

## Windows

1. Run `Roomier_0.1.0_x64-setup.exe`.
2. Windows says **Windows protected your PC**. Press **More info**, then **Run anyway**.
3. It installs for your account only and needs no administrator rights.

If the WebView2 runtime is missing, the installer downloads it from Microsoft. Windows 11 always has it.

To remove Roomier, open Settings, Apps, Installed apps. This also removes the daily look at free space.

## Linux and macOS

Not supported yet; contributions are welcome.

## Where your data is

See [PRIVACY.md](PRIVACY.md). Uninstalling does not remove it.
