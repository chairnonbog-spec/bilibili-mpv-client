# setup-mpv.ps1
# 为没有安装 Git LFS 的环境恢复 src-tauri/resources/mpv/ 下的运行时二进制。
#
# 用法（在仓库根目录）：
#   powershell -ExecutionPolicy Bypass -File scripts\setup-mpv.ps1
#
# 原理：优先使用 git lfs pull；若不可用，则从 GitHub Release v0.1.0 下载
#       libmpv-2.dll 与 mpv.exe（与仓库 LFS 对象内容一致）。

$ErrorActionPreference = "Stop"
$Repo = "chairnonbog-spec/bilibili-mpv-client"
$Tag = "v0.1.0"
$MpvDir = Join-Path $PSScriptRoot "..\src-tauri\resources\mpv"
$MpvDir = [System.IO.Path]::GetFullPath($MpvDir)

$Files = @(
    @{ Name = "libmpv-2.dll"; MinMB = 50 },
    @{ Name = "mpv.exe";      MinMB = 50 }
)

function Test-RealBinary($Path, $MinMB) {
    if (-not (Test-Path $Path)) { return $false }
    $sizeMB = (Get-Item $Path).Length / 1MB
    if ($sizeMB -lt $MinMB) {
        Write-Host "  ! $Path 只有 $([Math]::Round($sizeMB,2)) MB（可能是 Git LFS 指针文本）" -ForegroundColor Yellow
        return $false
    }
    return $true
}

New-Item -ItemType Directory -Force -Path $MpvDir | Out-Null

# 1) 已经是真实二进制就跳过
$allOk = $true
foreach ($f in $Files) {
    $dest = Join-Path $MpvDir $f.Name
    if (Test-RealBinary $dest $f.MinMB) {
        Write-Host "[ok] $($f.Name) 已存在 ($([Math]::Round((Get-Item $dest).Length/1MB,1)) MB)" -ForegroundColor Green
    } else {
        $allOk = $false
    }
}
if ($allOk) {
    Write-Host "mpv 运行时完整，无需处理。" -ForegroundColor Green
    exit 0
}

# 2) 尝试 git lfs pull（在仓库根目录执行）
$RepoRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
$lfs = Get-Command git-lfs -ErrorAction SilentlyContinue
if ($lfs) {
    Write-Host "尝试 git lfs pull ..." -ForegroundColor Cyan
    Push-Location $RepoRoot
    try {
        git lfs install --local 2>$null
        git lfs pull
        if ($LASTEXITCODE -eq 0) {
            $ok = $true
            foreach ($f in $Files) {
                if (-not (Test-RealBinary (Join-Path $MpvDir $f.Name) $f.MinMB)) { $ok = $false }
            }
            if ($ok) { Write-Host "git lfs pull 成功。" -ForegroundColor Green; exit 0 }
        }
    } finally {
        Pop-Location
    }
    Write-Host "git lfs pull 未拿到完整文件，改用 Release 下载 ..." -ForegroundColor Yellow
} else {
    Write-Host "未检测到 git-lfs，直接从 GitHub Release 下载 ..." -ForegroundColor Yellow
}

# 3) 从 Release 下载（curl.exe 在 Win10 1803+ 自带）
foreach ($f in $Files) {
    $dest = Join-Path $MpvDir $f.Name
    if (Test-RealBinary $dest $f.MinMB) { continue }

    $url = "https://github.com/$Repo/releases/download/$Tag/$($f.Name)"
    Write-Host "下载 $($f.Name) <- $url" -ForegroundColor Cyan

    # 优先 gh（私有仓库需要鉴权），否则 curl 直连（公开 Release 资产可匿名）
    $gh = Get-Command gh -ErrorAction SilentlyContinue
    if ($gh) {
        Push-Location $MpvDir
        try {
            gh release download $Tag --repo $Repo --pattern $f.Name --clobber --dir $MpvDir
        } finally { Pop-Location }
    } else {
        curl.exe -L --fail --retry 3 -o $dest $url
    }

    if (-not (Test-RealBinary $dest $f.MinMB)) {
        Write-Host "[ERROR] $($f.Name) 下载后仍不完整，请手动从 $url 下载到 $MpvDir" -ForegroundColor Red
        exit 1
    }
    Write-Host "[ok] $($f.Name) ($([Math]::Round((Get-Item $dest).Length/1MB,1)) MB)" -ForegroundColor Green
}

Write-Host "`nmpv 运行时已就绪：$MpvDir" -ForegroundColor Green
Write-Host "现在可以运行：npm install; npm run tauri dev" -ForegroundColor Green
