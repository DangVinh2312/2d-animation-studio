<#
.SYNOPSIS
  Smoke test M0 (lộ trình, M0 mục 3) cho máy Windows đích. Viết cho Windows PowerShell 5.1 trở lên.

.DESCRIPTION
  CHƯA CHẠY trên Windows ở thời điểm viết (máy phát triển là macOS) — lần chạy đầu hãy ghi kết
  quả hoặc lỗi cụ thể vào docs/nghiem-thu/M0-smoke.md, mục "Windows đích".

  Các bước:
    frontend_typecheck, frontend_build   tsc --noEmit và vite build (chạy trước vì crate Tauri cần
                                         apps\desktop\dist lúc biên dịch)
    cargo_build                          cargo build --workspace
    cargo_test_workspace                 test cả workspace, trừ các test smoke_ (chạy riêng)
    exporter_mp4                         test bị ignore mặc định của studio-exporter: gọi
                                         ensure_ffmpeg(target\ffmpeg) — TẢI FFmpeg nếu máy chưa có —
                                         rồi xuất MP4 có âm
    ffmpeg_repo                          target\ffmpeg\ffmpeg.exe (bản repo tự tải) chạy được
    ffmpeg                               bản FFmpeg dùng cho smoke: STUDIO_FFMPEG → PATH → target\ffmpeg
    smoke_mcp                            crates\studio-mcp\tests\smoke.rs: bốn phim mẫu v5 qua MCP
                                         stdio (mở/lưu, PNG, nhập WAV bằng add_voiceover, MP4) và
                                         generate_voiceover phải báo lỗi đúng trên Windows
    tauri_bundle                         pnpm build (tauri build)
    tauri_installer                      có tệp cài .exe/.msi mới trong target\release\bundle

  Log đầy đủ: target\smoke\<ngày giờ>.log. Mã thoát: 0 = không bước nào trượt, 1 = có bước trượt,
  2 = -Strict và còn bước NOT_RUN.

  Tệp này lưu ở UTF-8 có BOM để Windows PowerShell 5.1 đọc đúng tiếng Việt — giữ nguyên BOM khi sửa.

.PARAMETER Strict
  Coi bước NOT_RUN là chưa đạt (mã thoát 2).

.PARAMETER Full
  Xuất MP4 cả phim thay vì chỉ cảnh đầu (lâu hơn nhiều).

.PARAMETER SkipBundle
  Bỏ bước tauri_bundle (ghi NOT_RUN).

.PARAMETER NoDownload
  Không cho phép tải FFmpeg: bước exporter_mp4 chỉ chạy khi máy đã có FFmpeg.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File tools\smoke\run.ps1
#>
[CmdletBinding()]
param(
    [switch]$Strict,
    [switch]$Full,
    [switch]$SkipBundle,
    [switch]$NoDownload
)

$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8

$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
Set-Location -LiteralPath $Root
# cargo cài bằng rustup có thể chưa nằm trong PATH của phiên này
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
    if (Test-Path -LiteralPath (Join-Path $cargoBin 'cargo.exe')) {
        $env:PATH = "$cargoBin;$env:PATH"
    }
}

$Stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$LogDir = Join-Path $Root 'target\smoke'
$Log = Join-Path $LogDir "$Stamp.log"
$Work = Join-Path $LogDir ".work-$Stamp"
New-Item -ItemType Directory -Force -Path $Work | Out-Null
Set-Content -LiteralPath $Log -Value '' -Encoding UTF8
$Start = Get-Date
$Steps = New-Object 'System.Collections.Generic.List[object]'

# In ra màn hình và ghi vào log
function Say {
    param([string]$Text = '')
    Write-Host $Text
    Add-Content -LiteralPath $Log -Value $Text -Encoding UTF8
}

function Record {
    param([string]$Name, [string]$Status, [int]$Secs, [string]$Note)
    $Steps.Add([pscustomobject]@{ Name = $Name; Status = $Status; Secs = $Secs; Note = $Note })
    Say "  → ${Name}: $Status (${Secs}s) $Note"
}

# Cộng các dòng "test result:" của cargo thành một ghi chú ngắn
function Get-TestNote {
    param([string[]]$Lines)
    $passed = 0
    $failed = 0
    $ignored = 0
    $count = 0
    foreach ($line in $Lines) {
        if ($line -match '^test result:.*?(\d+) passed; (\d+) failed; (\d+) ignored') {
            $count += 1
            $passed += [int]$Matches[1]
            $failed += [int]$Matches[2]
            $ignored += [int]$Matches[3]
        }
    }
    if ($count -gt 0) {
        return "$passed đạt, $failed trượt, $ignored bỏ qua ($count dòng test result)"
    }
    return ''
}

# Invoke-Step <tên> <dòng lệnh> [biến môi trường]: chạy qua cmd.exe (pnpm là tệp .cmd), ghi stdout
# và stderr ra tệp rồi chép vào log, ghi PASS/FAIL và thời gian. Trả về $true nếu mã thoát là 0.
# Dòng lệnh không được chứa dấu nháy kép.
function Invoke-Step {
    param([string]$Name, [string]$CommandLine, [hashtable]$Environment = @{})
    $outFile = Join-Path $Work "$Name.stdout.txt"
    $errFile = Join-Path $Work "$Name.stderr.txt"
    Say ''
    Say "▶ ${Name}: $CommandLine"
    $saved = @{}
    foreach ($key in $Environment.Keys) {
        $saved[$key] = [Environment]::GetEnvironmentVariable($key, 'Process')
        [Environment]::SetEnvironmentVariable($key, [string]$Environment[$key], 'Process')
    }
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $code = -1
    try {
        $proc = Start-Process -FilePath $env:ComSpec -ArgumentList "/d /c $CommandLine" `
            -NoNewWindow -PassThru -RedirectStandardOutput $outFile -RedirectStandardError $errFile
        $null = $proc.Handle # giữ handle để ExitCode đọc được sau khi tiến trình thoát
        $proc.WaitForExit()
        $code = $proc.ExitCode
    } catch {
        Set-Content -LiteralPath $errFile -Value "Không chạy được lệnh: $_" -Encoding UTF8
    } finally {
        foreach ($key in $saved.Keys) {
            [Environment]::SetEnvironmentVariable($key, $saved[$key], 'Process')
        }
    }
    $watch.Stop()
    $secs = [int][Math]::Round($watch.Elapsed.TotalSeconds)
    $lines = @()
    foreach ($file in @($outFile, $errFile)) {
        if (Test-Path -LiteralPath $file) {
            $lines += @(Get-Content -LiteralPath $file -Encoding UTF8)
        }
    }
    Add-Content -LiteralPath $Log -Value "----- đầu ra [$Name] (mã thoát $code; stdout rồi stderr) -----" -Encoding UTF8
    if ($lines.Count -gt 0) {
        Add-Content -LiteralPath $Log -Value $lines -Encoding UTF8
    }
    Add-Content -LiteralPath $Log -Value "----- hết [$Name] -----" -Encoding UTF8
    $script:StepOutput[$Name] = $lines
    $note = Get-TestNote -Lines $lines
    if ($code -eq 0) {
        Record -Name $Name -Status 'PASS' -Secs $secs -Note $note
        return $true
    }
    Record -Name $Name -Status 'FAIL' -Secs $secs -Note "mã thoát $code. $note"
    Write-Host '  (30 dòng cuối, xem đủ trong log)'
    $lines | Select-Object -Last 30 | ForEach-Object { Write-Host $_ }
    return $false
}

function Test-Ffmpeg {
    param([string]$Path)
    if (-not $Path) { return $false }
    try {
        & $Path -version *> $null
        return ($LASTEXITCODE -eq 0)
    } catch {
        return $false
    }
}

function Get-FfmpegVersion {
    param([string]$Path)
    $first = [string](& $Path -version 2>$null | Select-Object -First 1)
    return ($first -replace ' Copyright.*$', '')
}

$StepOutput = @{}

# ---------------- Thông tin máy ----------------
Say "Smoke test M0 (Windows) — $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss zzz')"
Say "Repo: $Root"
if (Get-Command git -ErrorAction SilentlyContinue) {
    $rev = (& git rev-parse --short HEAD 2>$null)
    $dirty = @(& git status --porcelain 2>$null).Count
    Say "Git: $rev, $dirty mục chưa commit"
}
try {
    $os = Get-CimInstance Win32_OperatingSystem
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    $ramGb = [Math]::Round($os.TotalVisibleMemorySize / 1MB)
    Say "Hệ điều hành: $($os.Caption) $($os.Version) ($($os.OSArchitecture))"
    Say "CPU: $($cpu.Name.Trim()), $($cpu.NumberOfLogicalProcessors) luồng, RAM $ramGb GB"
} catch {
    Say "Không đọc được thông tin máy: $_"
}
Say "PowerShell: $($PSVersionTable.PSVersion)"
foreach ($tool in @('rustc', 'cargo', 'node', 'pnpm')) {
    if (Get-Command $tool -ErrorAction SilentlyContinue) {
        $version = (& cmd.exe /d /c "$tool --version" 2>$null | Select-Object -First 1)
        Say "${tool}: $version"
    } else {
        Say "${tool}: KHÔNG CÓ trong PATH"
    }
}

# ---------------- Frontend ----------------
$hasPnpm = [bool](Get-Command pnpm -ErrorAction SilentlyContinue)
if ($hasPnpm) {
    if (-not (Test-Path -LiteralPath (Join-Path $Root 'node_modules'))) {
        $null = Invoke-Step -Name 'frontend_install' -CommandLine 'pnpm install --frozen-lockfile'
    }
    $null = Invoke-Step -Name 'frontend_typecheck' -CommandLine 'pnpm --filter desktop typecheck'
    $null = Invoke-Step -Name 'frontend_build' -CommandLine 'pnpm --filter desktop build'
} else {
    Say ''
    Record -Name 'frontend_typecheck' -Status 'NOT_RUN' -Secs 0 -Note 'không có pnpm trong PATH'
    Record -Name 'frontend_build' -Status 'NOT_RUN' -Secs 0 -Note 'không có pnpm trong PATH'
}

# ---------------- Rust ----------------
$null = Invoke-Step -Name 'cargo_build' -CommandLine 'cargo build --workspace'
$null = Invoke-Step -Name 'cargo_test_workspace' `
    -CommandLine 'cargo test --workspace --features studio-core/schema -- --skip smoke_'

# ---------------- FFmpeg của repo ----------------
$repoFfmpeg = Join-Path $Root 'target\ffmpeg\ffmpeg.exe'
$pathFfmpeg = Get-Command ffmpeg.exe -ErrorAction SilentlyContinue
$haveAny = [bool]$pathFfmpeg -or (Test-Ffmpeg -Path $repoFfmpeg)
if ($NoDownload -and -not $haveAny) {
    Say ''
    Record -Name 'exporter_mp4' -Status 'NOT_RUN' -Secs 0 -Note 'chưa có FFmpeg và -NoDownload cấm tải'
} else {
    # ensure_ffmpeg: dùng ffmpeg.exe trong PATH nếu có, không thì tải bản dựng sẵn về target\ffmpeg
    $null = Invoke-Step -Name 'exporter_mp4' `
        -CommandLine 'cargo test -p studio-exporter -- --ignored --nocapture exports_mp4_with_audio'
}
Say ''
Say '▶ ffmpeg_repo: bản FFmpeg repo tự tải về target\ffmpeg'
if (Test-Ffmpeg -Path $repoFfmpeg) {
    Record -Name 'ffmpeg_repo' -Status 'PASS' -Secs 0 -Note "$repoFfmpeg — $(Get-FfmpegVersion -Path $repoFfmpeg)"
} elseif (Test-Path -LiteralPath $repoFfmpeg) {
    Record -Name 'ffmpeg_repo' -Status 'FAIL' -Secs 0 -Note "$repoFfmpeg có nhưng không chạy được -version"
} elseif ($pathFfmpeg) {
    Record -Name 'ffmpeg_repo' -Status 'NOT_RUN' -Secs 0 `
        -Note "PATH đã có $($pathFfmpeg.Path) nên repo không tải bản riêng; tạm gỡ khỏi PATH rồi chạy lại để kiểm đường tải"
} else {
    Record -Name 'ffmpeg_repo' -Status 'FAIL' -Secs 0 -Note "không có $repoFfmpeg (tải lỗi? xem bước exporter_mp4)"
}

# ---------------- FFmpeg dùng cho smoke ----------------
$ffmpeg = ''
$ffmpegSource = ''
if ($env:STUDIO_FFMPEG) {
    $ffmpeg = $env:STUDIO_FFMPEG
    $ffmpegSource = 'STUDIO_FFMPEG'
} elseif ($pathFfmpeg) {
    $ffmpeg = $pathFfmpeg.Path
    $ffmpegSource = 'PATH'
} elseif (Test-Path -LiteralPath $repoFfmpeg) {
    $ffmpeg = $repoFfmpeg
    $ffmpegSource = 'target\ffmpeg'
}
Say ''
Say '▶ ffmpeg: bản FFmpeg dùng cho smoke MCP'
if ($ffmpeg -and (Test-Ffmpeg -Path $ffmpeg)) {
    Record -Name 'ffmpeg' -Status 'PASS' -Secs 0 -Note "${ffmpegSource}: $ffmpeg — $(Get-FfmpegVersion -Path $ffmpeg)"
} elseif ($ffmpeg) {
    Record -Name 'ffmpeg' -Status 'FAIL' -Secs 0 -Note "${ffmpegSource}: '$ffmpeg' không chạy được -version"
    $ffmpeg = ''
} else {
    Record -Name 'ffmpeg' -Status 'NOT_RUN' -Secs 0 -Note 'không có FFmpeg (đặt STUDIO_FFMPEG, cài vào PATH, hoặc bỏ -NoDownload)'
}

# ---------------- Smoke MCP ----------------
$smokeEnv = @{}
if ($ffmpeg) {
    $smokeEnv['STUDIO_FFMPEG'] = $ffmpeg
    $smokeEnv['STUDIO_SMOKE_REQUIRE_FFMPEG'] = '1'
}
if ($Full) {
    $smokeEnv['STUDIO_SMOKE_FULL'] = '1'
}
$null = Invoke-Step -Name 'smoke_mcp' -Environment $smokeEnv `
    -CommandLine 'cargo test -p studio-mcp --test smoke -- --nocapture'

# Gom các dòng SMOKE|<phim>|<bước>|<trạng thái>|<ms>|<chi tiết> do test in ra
$smokeLines = @()
foreach ($line in @($StepOutput['smoke_mcp'])) {
    if ($line -match '(SMOKE\|.*)$') {
        $smokeLines += $Matches[1]
    }
}
$smokeLines = @($smokeLines | Sort-Object)
$films = 4
foreach ($step in @('mcp_stdio', 'mo_luu', 'png', 'wav', 'mp4')) {
    $pass = @($smokeLines | Where-Object { $_ -match "^SMOKE\|[^|]*\|$step\|PASS\|" }).Count
    $skip = @($smokeLines | Where-Object { $_ -match "^SMOKE\|[^|]*\|$step\|NOT_RUN\|" }).Count
    $fail = @($smokeLines | Where-Object { $_ -match "^SMOKE\|[^|]*\|$step\|FAIL\|" }).Count
    $note = "$pass/$films phim đạt, $skip chưa chạy, $fail trượt"
    if ($step -eq 'wav') {
        $note += ' (đường nhập WAV bằng add_voiceover)'
    }
    if (($fail -gt 0) -or (($pass + $skip) -lt $films)) {
        Record -Name "smoke_$step" -Status 'FAIL' -Secs 0 -Note $note
    } elseif ($skip -gt 0) {
        Record -Name "smoke_$step" -Status 'NOT_RUN' -Secs 0 -Note $note
    } else {
        Record -Name "smoke_$step" -Status 'PASS' -Secs 0 -Note $note
    }
}
$voiceLine = @($smokeLines | Where-Object { $_ -match '^SMOKE\|generate_voiceover\|' }) | Select-Object -First 1
if ($voiceLine) {
    $parts = $voiceLine.Split('|')
    Record -Name 'smoke_generate_voiceover_loi' -Status $parts[3] -Secs 0 -Note $parts[5]
} else {
    Record -Name 'smoke_generate_voiceover_loi' -Status 'FAIL' -Secs 0 `
        -Note 'test smoke_generate_voiceover_bao_loi_ngoai_macos không in kết quả'
}

# ---------------- Gói Tauri ----------------
if ($SkipBundle) {
    Say ''
    Record -Name 'tauri_bundle' -Status 'NOT_RUN' -Secs 0 -Note 'bỏ qua theo -SkipBundle'
} elseif (-not $hasPnpm) {
    Say ''
    Record -Name 'tauri_bundle' -Status 'NOT_RUN' -Secs 0 -Note 'không có pnpm trong PATH'
} else {
    $built = Invoke-Step -Name 'tauri_bundle' -CommandLine 'pnpm build'
    $bundleDir = Join-Path $Root 'target\release\bundle'
    $installers = @()
    if (Test-Path -LiteralPath $bundleDir) {
        $installers = @(Get-ChildItem -LiteralPath $bundleDir -Recurse -File |
                Where-Object { $_.Extension -in @('.exe', '.msi') -and $_.LastWriteTime -ge $Start })
    }
    if ($built -and $installers.Count -eq 0) {
        Record -Name 'tauri_installer' -Status 'FAIL' -Secs 0 `
            -Note "pnpm build xong nhưng không có .exe/.msi mới trong $bundleDir"
    } elseif ($built) {
        $list = ($installers | ForEach-Object { "$($_.Name) ($([Math]::Round($_.Length / 1MB, 1)) MB)" }) -join ', '
        Record -Name 'tauri_installer' -Status 'PASS' -Secs 0 -Note $list
    } else {
        Record -Name 'tauri_installer' -Status 'NOT_RUN' -Secs 0 -Note 'pnpm build trượt nên không có tệp cài để kiểm'
    }
}

# ---------------- Tóm tắt ----------------
$total = [int][Math]::Round(((Get-Date) - $Start).TotalSeconds)
$fails = @($Steps | Where-Object { $_.Status -eq 'FAIL' }).Count
$skips = @($Steps | Where-Object { $_.Status -eq 'NOT_RUN' }).Count
Say ''
Say "================ TÓM TẮT SMOKE M0 — WINDOWS ($Stamp) ================"
Say ('{0,-30} {1,-8} {2,6}  {3}' -f 'Bước', 'Kết quả', 'Giây', 'Ghi chú')
foreach ($s in $Steps) {
    Say ('{0,-30} {1,-8} {2,6}  {3}' -f $s.Name, $s.Status, $s.Secs, $s.Note)
}

Say ''
Say 'Từng phim (từ tests\smoke.rs):'
if ($smokeLines.Count -gt 0) {
    foreach ($line in $smokeLines) {
        $p = $line.Split('|')
        Say ('  {0,-20} {1,-16} {2,-8} {3,9}  {4}' -f $p[1], $p[2], $p[3], $p[4], ($p[5..($p.Count - 1)] -join '|'))
    }
} else {
    Say '  (không có dòng SMOKE nào — test smoke không chạy tới bước đầu)'
}

Say ''
Say 'Các dòng test result:'
foreach ($name in @($StepOutput.Keys | Sort-Object)) {
    foreach ($line in @($StepOutput[$name])) {
        if ($line -match '^test result:') {
            Say "  [$name] $line"
        }
    }
}

Say ''
if ($fails -gt 0) {
    Say "KẾT QUẢ: TRƯỢT — $fails bước trượt, $skips bước NOT_RUN, tổng ${total}s"
    $code = 1
} elseif ($skips -gt 0) {
    Say "KẾT QUẢ: ĐẠT CÁC BƯỚC ĐÃ CHẠY — còn $skips bước NOT_RUN (chưa được kiểm), tổng ${total}s"
    if ($Strict) { $code = 2 } else { $code = 0 }
} else {
    Say "KẾT QUẢ: ĐẠT — mọi bước đã chạy và đạt, tổng ${total}s"
    $code = 0
}
Say "Log: $Log"
Say 'Hãy chép bảng tóm tắt (hoặc lỗi cụ thể) vào docs\nghiem-thu\M0-smoke.md, mục "Windows đích".'
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
exit $code
