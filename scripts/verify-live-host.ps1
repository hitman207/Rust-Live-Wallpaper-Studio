[CmdletBinding()]
param(
    [string]$HostExe = 'src-tauri/binaries/wallpaper-live-host-x86_64-pc-windows-msvc.exe',
    [Parameter(Mandatory = $true)]
    [string]$VideoFile,
    [string]$PipeName = "wallpaper-studio-live-test-$PID",
    [int]$TimeoutSeconds = 20
)

$ErrorActionPreference = 'Stop'

function ConvertTo-Arg {
    param([string]$Value)
    if ($Value.Length -gt 0 -and $Value -notmatch '[\s"]') { return $Value }
    $escaped = $Value -replace '(\\*)"', '$1$1\"'
    $escaped = $escaped -replace '(\\+)$', '$1$1'
    return '"' + $escaped + '"'
}

function Get-TaskText {
    param($Task, [int]$WaitMs = 1500)
    if ($null -eq $Task) { return '' }
    try {
        if ($Task.Wait($WaitMs)) { return [string]$Task.Result }
    } catch { }
    return ''
}

function Get-ExitDetail {
    param($Process, $StderrTask, $StdoutTask)
    if (-not $Process.HasExited) { return 'process is still running' }
    $code = $Process.ExitCode
    $stderr = (Get-TaskText -Task $StderrTask).Trim()
    $stdout = (Get-TaskText -Task $StdoutTask).Trim()
    $detail = "exit code $code"
    if ($stderr) { $detail += "; stderr: $stderr" }
    if ($stdout) { $detail += "; stdout: $stdout" }
    return $detail
}

function Read-HostEvent {
    param($Reader, $Process, [int]$TimeoutMs, [string]$Context, $StderrTask, $StdoutTask)
    if ($TimeoutMs -lt 1) { $TimeoutMs = 1 }
    $task = $Reader.ReadLineAsync()
    try {
        $completed = $task.Wait($TimeoutMs)
    } catch {
        if ($Process.HasExited) {
            throw "Live host exited while waiting for $Context ($(Get-ExitDetail -Process $Process -StderrTask $StderrTask -StdoutTask $StdoutTask))."
        }
        throw "Failed reading from live host while waiting for ${Context}: $($_.Exception.Message)"
    }
    if (-not $completed) {
        throw "Timed out after $TimeoutSeconds s waiting for $Context."
    }
    $line = $task.Result
    if ($null -eq $line) {
        if ($Process.HasExited) {
            throw "Live host exited before sending $Context ($(Get-ExitDetail -Process $Process -StderrTask $StderrTask -StdoutTask $StdoutTask))."
        }
        throw "Live host closed the pipe before sending $Context."
    }
    try {
        return ($line | ConvertFrom-Json)
    } catch {
        throw "Live host sent invalid JSON while waiting for ${Context}: $line"
    }
}

function Send-HostCommand {
    param($Writer, [string]$Line, $Process, $StderrTask, $StdoutTask)
    try {
        $Writer.WriteLine($Line)
    } catch {
        $state = 'process is still running'
        if ($Process.HasExited) {
            $state = Get-ExitDetail -Process $Process -StderrTask $StderrTask -StdoutTask $StdoutTask
        }
        throw "Failed to send $Line to live host ($state): $($_.Exception.Message)"
    }
}

function Wait-ForStatusPhase {
    param($Reader, $Process, [int]$TimeoutMs, [string]$ExpectedPhase, [string]$Context, $StderrTask, $StdoutTask)
    $deadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
    while ($true) {
        $remaining = [int]($deadline - [DateTime]::UtcNow).TotalMilliseconds
        if ($remaining -le 0) {
            throw "Timed out after $TimeoutSeconds s waiting for $Context (expected status phase '$ExpectedPhase')."
        }
        $event = Read-HostEvent -Reader $Reader -Process $Process -TimeoutMs $remaining -Context $Context -StderrTask $StderrTask -StdoutTask $StdoutTask
        if ($event.type -eq 'error') {
            throw "Live host reported error while waiting for ${Context}: $($event.message)"
        }
        if ($event.type -eq 'status' -and $event.phase -eq $ExpectedPhase) {
            return
        }
    }
}

$exitCode = 0
$pipe = $null
$proc = $null
$reader = $null
$writer = $null
$stderrTask = $null
$stdoutTask = $null

try {
    if ($TimeoutSeconds -lt 1) { throw '-TimeoutSeconds must be at least 1.' }
    $timeoutMs = [int]($TimeoutSeconds * 1000)
    if ([string]::IsNullOrWhiteSpace($PipeName)) { throw '-PipeName must not be empty.' }

    $repoRoot = Split-Path -Parent $PSScriptRoot
    if (-not [System.IO.Path]::IsPathRooted($HostExe)) {
        $HostExe = Join-Path $repoRoot $HostExe
    }
    if (-not (Test-Path -LiteralPath $HostExe -PathType Leaf)) {
        throw "Live host executable not found: $HostExe"
    }
    $HostExe = (Resolve-Path -LiteralPath $HostExe).Path

    if (-not (Test-Path -LiteralPath $VideoFile -PathType Leaf)) {
        throw "Video file not found: $VideoFile"
    }
    $VideoFile = (Resolve-Path -LiteralPath $VideoFile).Path
    if ([System.IO.Path]::GetExtension($VideoFile) -ne '.mp4') {
        throw "VideoFile must be a real .mp4 file: $VideoFile"
    }

    $pipe = [System.IO.Pipes.NamedPipeServerStream]::new(
        $PipeName,
        [System.IO.Pipes.PipeDirection]::InOut,
        1,
        [System.IO.Pipes.PipeTransmissionMode]::Byte,
        [System.IO.Pipes.PipeOptions]::Asynchronous)
    $waitAsync = $pipe.BeginWaitForConnection($null, $null)
    Write-Host "PASS: named pipe server listening on '$PipeName'"

    $hostArgs = @(
        '--file', $VideoFile,
        '--id', 'verify-live',
        '--pipe', $PipeName,
        '--parent-pid', [string]$PID,
        '--pause-on-fullscreen', '0',
        '--pause-on-battery', '0',
        '--windowed'
    )
    $argLine = ($hostArgs | ForEach-Object { ConvertTo-Arg $_ }) -join ' '

    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $HostExe
    $psi.Arguments = $argLine
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardError = $true
    $psi.RedirectStandardOutput = $true
    $utf8 = [System.Text.UTF8Encoding]::new($false)
    $psi.StandardErrorEncoding = $utf8
    $psi.StandardOutputEncoding = $utf8

    $proc = [System.Diagnostics.Process]::Start($psi)
    if ($null -eq $proc) { throw "Failed to start live host: $HostExe" }
    $stderrTask = $proc.StandardError.ReadToEndAsync()
    $stdoutTask = $proc.StandardOutput.ReadToEndAsync()

    $deadline = [DateTime]::UtcNow.AddMilliseconds($timeoutMs)
    $connected = $false
    while (-not $connected) {
        if ($waitAsync.IsCompleted) {
            $pipe.EndWaitForConnection($waitAsync)
            $connected = $true
            break
        }
        if ($proc.HasExited) {
            $detail = Get-ExitDetail -Process $proc -StderrTask $stderrTask -StdoutTask $stdoutTask
            throw "Live host exited before connecting to pipe '$PipeName' ($detail)."
        }
        if ([DateTime]::UtcNow -ge $deadline) {
            throw "Timed out after $TimeoutSeconds s waiting for live host to connect to pipe '$PipeName'."
        }
        Start-Sleep -Milliseconds 50
    }
    Write-Host "PASS: live host connected to named pipe '$PipeName'"

    $reader = [System.IO.StreamReader]::new($pipe, $utf8, $false, 4096, $true)
    $writer = [System.IO.StreamWriter]::new($pipe, $utf8, 4096, $true)
    $writer.AutoFlush = $true
    $writer.NewLine = "`n"

    $sawReady = $false
    $sawPlaying = $false
    $deadline = [DateTime]::UtcNow.AddMilliseconds($timeoutMs)
    while (-not ($sawReady -and $sawPlaying)) {
        $remaining = [int]($deadline - [DateTime]::UtcNow).TotalMilliseconds
        if ($remaining -le 0) {
            throw "Timed out after $TimeoutSeconds s waiting for startup handshake (ready=$sawReady, playing=$sawPlaying)."
        }
        $event = Read-HostEvent -Reader $reader -Process $proc -TimeoutMs $remaining -Context 'startup handshake' -StderrTask $stderrTask -StdoutTask $stdoutTask
        if ($event.type -eq 'ready') {
            if (-not $sawReady) {
                $sawReady = $true
                Write-Host 'PASS: live host sent ready event'
            }
        } elseif ($event.type -eq 'status' -and $event.phase -eq 'playing') {
            $sawPlaying = $true
        } elseif ($event.type -eq 'error') {
            throw "Live host reported error during startup: $($event.message)"
        }
    }
    Write-Host "PASS: live host reported status phase 'playing'"

    Send-HostCommand -Writer $writer -Line '{"cmd":"pause"}' -Process $proc -StderrTask $stderrTask -StdoutTask $stdoutTask
    Wait-ForStatusPhase -Reader $reader -Process $proc -TimeoutMs $timeoutMs -ExpectedPhase 'paused_user' -Context 'status after pause' -StderrTask $stderrTask -StdoutTask $stdoutTask
    Write-Host "PASS: pause -> status phase 'paused_user'"

    Send-HostCommand -Writer $writer -Line '{"cmd":"resume"}' -Process $proc -StderrTask $stderrTask -StdoutTask $stdoutTask
    Wait-ForStatusPhase -Reader $reader -Process $proc -TimeoutMs $timeoutMs -ExpectedPhase 'playing' -Context 'status after resume' -StderrTask $stderrTask -StdoutTask $stdoutTask
    Write-Host "PASS: resume -> status phase 'playing'"

    Send-HostCommand -Writer $writer -Line '{"cmd":"policy","pauseOnFullscreen":false,"pauseOnBattery":false}' -Process $proc -StderrTask $stderrTask -StdoutTask $stdoutTask
    Start-Sleep -Milliseconds 300
    if ($proc.HasExited) {
        $detail = Get-ExitDetail -Process $proc -StderrTask $stderrTask -StdoutTask $stdoutTask
        throw "Live host exited after policy command ($detail)."
    }
    Write-Host 'PASS: policy command accepted (host still running)'

    Send-HostCommand -Writer $writer -Line '{"cmd":"stop"}' -Process $proc -StderrTask $stderrTask -StdoutTask $stdoutTask
    if (-not $proc.WaitForExit($timeoutMs)) {
        throw "Timed out after $TimeoutSeconds s waiting for live host to exit after stop."
    }
    if ($proc.ExitCode -ne 0) {
        $detail = Get-ExitDetail -Process $proc -StderrTask $stderrTask -StdoutTask $stdoutTask
        throw "Live host exited with a non-zero code after stop ($detail)."
    }
    Write-Host 'PASS: stop -> live host exited cleanly (exit code 0)'
}
catch {
    $ex = $_.Exception
    while (($ex -is [System.Management.Automation.MethodInvocationException] -or $ex -is [System.AggregateException]) -and $null -ne $ex.InnerException) {
        $ex = $ex.InnerException
    }
    Write-Host "FAIL: $($ex.Message)" -ForegroundColor Red
    $exitCode = 1
}
finally {
    if ($null -ne $proc) {
        try {
            if (-not $proc.HasExited) {
                $proc.Kill()
                [void]$proc.WaitForExit(3000)
            }
        } catch { }
        if ($null -ne $stderrTask) { try { [void]$stderrTask.Wait(1000) } catch { } }
        if ($null -ne $stdoutTask) { try { [void]$stdoutTask.Wait(1000) } catch { } }
    }
    if ($null -ne $writer) { try { $writer.Dispose() } catch { } }
    if ($null -ne $reader) { try { $reader.Dispose() } catch { } }
    if ($null -ne $pipe) {
        try { if ($pipe.IsConnected) { $pipe.Disconnect() } } catch { }
        try { $pipe.Dispose() } catch { }
    }
    if ($null -ne $proc) { try { $proc.Dispose() } catch { } }
}

exit $exitCode
