# Run in a disposable Windows CI account. Never change a developer's installation.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:CLIMIT_RUNNER -ne 'github-hosted') {
    throw 'This installation test requires a GitHub-hosted Windows runner.'
}
$bundles = @(Get-ChildItem 'target/release/bundle/nsis/*.exe')
if ($bundles.Count -ne 1) { throw 'Expected one NSIS package' }
$dir = Join-Path $env:RUNNER_TEMP 'Climit Проверка'
if (Test-Path -LiteralPath $dir) { throw "Destination already exists $dir" }
$desktop = Join-Path $dir 'climit-desktop.exe'
$cli = Join-Path $dir 'climit.exe'
$uninstall = Join-Path $dir 'uninstall.exe'
# Keep a profile alive across the installer lifecycle, outside the app directory.
$profileDir = Join-Path $env:RUNNER_TEMP ('Climit profile ' + [guid]::NewGuid())
$env:CODEX_HOME = Join-Path $profileDir 'codex'
$env:CLIMIT_HOME = Join-Path $profileDir 'store'
$env:CLAUDE_CONFIG_DIR = Join-Path $profileDir 'claude'
$env:CLIMIT_GEMINI_HOME = Join-Path $profileDir 'gemini'
$env:CLIMIT_AGY_BIN = Join-Path $profileDir 'no-live-agy.exe'
$foreign = Join-Path $env:CODEX_HOME 'hooks.json'
$note = Join-Path $env:CLIMIT_HOME 'handoffs/work/record/summary.md'
[void][IO.Directory]::CreateDirectory($env:CODEX_HOME)
[void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($note))
[IO.File]::WriteAllText($foreign, '{"hooks":{"PreToolUse":[{"hooks":[{"command":"foreign"}]}]}}')
[IO.File]::WriteAllText($note, 'Keep this summary')
$expected = @{}
foreach ($file in @($note, $foreign)) {
    $expected[$file] = (Get-FileHash -LiteralPath $file).Hash
}
function Assert-ClimitProfilePreserved {
    foreach ($file in $expected.Keys) {
        if ((Get-FileHash -LiteralPath $file).Hash -ne $expected[$file]) {
            throw "Installer changed $file"
        }
    }
}
try {
    foreach ($phase in @('install','reinstall')) {
        # NSIS expects /D last, with the entire path unquoted.
        $process = Start-Process -FilePath $bundles[0].FullName -ArgumentList "/S /D=$dir" -Wait -PassThru
        if ($process.ExitCode -ne 0) { throw "$phase failed" }
        foreach ($file in @($desktop, $cli, $uninstall)) {
            if (!(Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing $file" }
        }
        Assert-ClimitProfilePreserved
        node tests/smoke.mjs $desktop
        if ($LASTEXITCODE -ne 0) { throw "Installed smoke test failed during $phase" }
    }
} finally {
    if (Test-Path -LiteralPath $uninstall) {
        $process = Start-Process -FilePath $uninstall -ArgumentList '/S' -Wait -PassThru
        if ($process.ExitCode -ne 0) { throw 'Uninstall failed' }
    }
}
if ((Test-Path -LiteralPath $desktop) -or (Test-Path -LiteralPath $cli)) {
    throw 'Climit executables left behind after uninstall'
}
Assert-ClimitProfilePreserved
