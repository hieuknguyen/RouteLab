param([Parameter(Mandatory=$true)][string]$ExePath)
$ErrorActionPreference = 'Stop'
$binaryPath = (Resolve-Path -LiteralPath $ExePath).Path
$tool = Get-Command mt.exe -ErrorAction SilentlyContinue
if ($tool) { $manifestTool = $tool.Source }
else {
    $sdkBin = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $manifestTool = Get-ChildItem -LiteralPath $sdkBin -Directory |
        Where-Object { $_.Name -match '^10\.\d+\.\d+\.\d+$' } |
        Sort-Object { [version]$_.Name } -Descending |
        ForEach-Object { Join-Path $_.FullName 'x64\mt.exe' } |
        Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
}
if (-not $manifestTool) { throw 'Windows SDK mt.exe is required to verify the embedded Administrator manifest.' }
$outputPath = Join-Path (Split-Path -Parent $binaryPath) 'routelab-verified.manifest'
& $manifestTool '-nologo' "-inputresource:$binaryPath;#1" "-out:$outputPath"
if ($LASTEXITCODE -ne 0) { throw 'Could not extract the executable manifest.' }
[xml]$document = Get-Content -LiteralPath $outputPath -Raw
$namespaces = New-Object System.Xml.XmlNamespaceManager($document.NameTable)
$namespaces.AddNamespace('v3', 'urn:schemas-microsoft-com:asm.v3')
$level = $document.SelectSingleNode('//v3:requestedExecutionLevel', $namespaces)
if (-not $level -or $level.level -ne 'requireAdministrator' -or $level.uiAccess -ne 'false') {
    throw 'Production EXE must request requireAdministrator with uiAccess=false.'
}
Write-Output 'Production EXE manifest verified: requireAdministrator, uiAccess=false.'
