param(
    [string]$ExePath = (Join-Path (Split-Path -Parent $PSScriptRoot) "target\release\krakel.exe"),
    [string]$StartMenuDir = [Environment]::GetFolderPath("Programs"),
    [switch]$Unregister
)

$ErrorActionPreference = "Stop"
$Aumid = "ColinRice.Krakel.Desktop"
$LinkName = "Krakel.lnk"
$RegPath = "HKCU:\Software\Classes\AppUserModelId\$Aumid"

if ($Unregister) {
    Remove-Item -Path $RegPath -Recurse -Force -ErrorAction SilentlyContinue
    $lnk = Join-Path $StartMenuDir $LinkName
    if (Test-Path -LiteralPath $lnk) { Remove-Item -LiteralPath $lnk -Force }
    Write-Host "Unregistered $Aumid"
    exit 0
}

$ExePath = [System.IO.Path]::GetFullPath($ExePath)
if (-not (Test-Path -LiteralPath $ExePath)) {
    Write-Warning "Executable not found yet: $ExePath (shortcut will point there once built)"
}

New-Item -Path $RegPath -Force | Out-Null
Set-ItemProperty -Path $RegPath -Name "DisplayName" -Value "Krakel"
Set-ItemProperty -Path $RegPath -Name "IconUri" -Value $ExePath

New-Item -ItemType Directory -Path $StartMenuDir -Force | Out-Null
$lnkPath = Join-Path $StartMenuDir $LinkName
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($lnkPath)
$shortcut.TargetPath = $ExePath
$shortcut.WorkingDirectory = Split-Path -Parent $ExePath
$shortcut.Description = "Krakel Desktop Player"
$shortcut.IconLocation = "$ExePath,0"
$shortcut.Save()

$code = @'
using System;
using System.Runtime.InteropServices;

public static class KrakelShortcutAumid {
    [StructLayout(LayoutKind.Sequential, Pack = 4)]
    struct PropertyKey { public Guid fmtid; public uint pid; }

    [StructLayout(LayoutKind.Explicit)]
    struct PropVariant {
        [FieldOffset(0)] public ushort vt;
        [FieldOffset(8)] public IntPtr pwszVal;
    }

    [ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IPropertyStore {
        void GetCount(out uint cProps);
        void GetAt(uint iProp, out PropertyKey pkey);
        void GetValue(ref PropertyKey key, out PropVariant pv);
        void SetValue(ref PropertyKey key, ref PropVariant pv);
        void Commit();
    }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    static extern int SHGetPropertyStoreFromParsingName(string path, IntPtr pbc, uint flags, ref Guid riid, out IPropertyStore store);

    [DllImport("ole32.dll")]
    static extern int PropVariantClear(ref PropVariant pv);

    public static void Set(string shortcutPath, string aumid) {
        var iid = new Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99");
        IPropertyStore store;
        int hr = SHGetPropertyStoreFromParsingName(shortcutPath, IntPtr.Zero, 2, ref iid, out store);
        if (hr != 0) Marshal.ThrowExceptionForHR(hr);
        var key = new PropertyKey { fmtid = new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3"), pid = 5 };
        var pv = new PropVariant { vt = 31, pwszVal = Marshal.StringToCoTaskMemUni(aumid) };
        try {
            store.SetValue(ref key, ref pv);
            store.Commit();
        } finally {
            PropVariantClear(ref pv);
        }
    }
}
'@

try {
    Add-Type -TypeDefinition $code -Language CSharp
    [KrakelShortcutAumid]::Set($lnkPath, $Aumid)
} catch {
    Write-Warning "Shortcut created, but AUMID property store tagging failed: $($_.Exception.Message)"
}

Write-Host "Registered AUMID $Aumid -> $lnkPath"
