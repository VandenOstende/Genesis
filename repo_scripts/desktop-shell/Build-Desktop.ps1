param([Parameter(Mandatory=$true)][string]$SdkPackage,[string]$OutputDirectory = (Join-Path $PSScriptRoot 'bin'))
$ErrorActionPreference='Stop'
$Expected='EF128016DD1E51C59178C827ED5B8AA3322C57AFA8675D930F8109505542AD74'
if((Get-FileHash -LiteralPath $SdkPackage -Algorithm SHA256).Hash -ne $Expected){throw 'Wrong WebView2 NuGet package (expected Microsoft.Web.WebView2 1.0.2903.40).'}
$OutputDirectory=[IO.Path]::GetFullPath($OutputDirectory)
if(Test-Path -LiteralPath $OutputDirectory){throw 'Choose a new build output directory; no existing executable is overwritten.'}
New-Item -ItemType Directory -Path $OutputDirectory -ErrorAction Stop|Out-Null
Add-Type -AssemblyName System.IO.Compression.FileSystem
$files=@{
'lib/net462/Microsoft.Web.WebView2.Core.dll'='Microsoft.Web.WebView2.Core.dll'
'lib/net462/Microsoft.Web.WebView2.WinForms.dll'='Microsoft.Web.WebView2.WinForms.dll'
'runtimes/win-x64/native/WebView2Loader.dll'='WebView2Loader.dll'
'LICENSE.txt'='WebView2-LICENSE.txt'
'NOTICE.txt'='WebView2-NOTICE.txt'
}
$zip=[IO.Compression.ZipFile]::OpenRead([IO.Path]::GetFullPath($SdkPackage))
try{foreach($key in $files.Keys){$entry=$zip.GetEntry($key);if(-not $entry){throw "Missing SDK file $key"};[IO.Compression.ZipFileExtensions]::ExtractToFile($entry,(Join-Path $OutputDirectory $files[$key]),$false)}}finally{$zip.Dispose()}
foreach($name in $files.Values|Where-Object {$_ -like '*.dll'}){
  $signature=Get-AuthenticodeSignature -LiteralPath (Join-Path $OutputDirectory $name)
  if($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'CN=Microsoft Corporation,'){throw "Unverified Microsoft DLL $name"}
}
$csc=Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$exe=Join-Path $OutputDirectory 'Genesis.exe'
& $csc /nologo /target:winexe /platform:x64 /optimize+ /utf8output /reference:System.dll /reference:System.Core.dll /reference:System.Windows.Forms.dll /reference:System.Drawing.dll /reference:System.Net.Http.dll /reference:System.Web.Extensions.dll ("/reference:"+ (Join-Path $OutputDirectory 'Microsoft.Web.WebView2.Core.dll')) ("/reference:"+ (Join-Path $OutputDirectory 'Microsoft.Web.WebView2.WinForms.dll')) ("/win32icon:"+(Join-Path $PSScriptRoot 'genesis.ico')) ("/resource:"+(Join-Path $PSScriptRoot '..\..\cb_browser_ui\assets\branding\genesis-banner.png')+",Genesis.Banner.png") ("/out:"+$exe) (Join-Path $PSScriptRoot 'GenesisDesktop.cs')
if($LASTEXITCODE -ne 0){throw 'Native Genesis Desktop compilation failed'}
Get-ChildItem -LiteralPath $OutputDirectory -File|Get-FileHash -Algorithm SHA256|Format-Table -AutoSize
