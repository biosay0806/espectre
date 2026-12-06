# ESPectre 演示工具（Windows PowerShell 5.1 兼容，零外部依赖）
# 用途：在任意 Windows 电脑上，通过 WiFi 控制两块 ESPectre 板子并打开网页界面。
param(
    [string]$Action = "menu",
    [string]$Target = ""
)

$ErrorActionPreference = "Continue"
# 编码交由调用方（bat 里 chcp 936）统一，这里不强制改，避免双重转码
try { [Console]::OutputEncoding = [System.Text.Encoding]::GetEncoding(936) } catch {}

$Root    = Split-Path -Parent $MyInvocation.MyCommand.Path
$CfgPath = Join-Path $Root "devices.json"
$Port    = 62587
$Origin  = "https://espectre.dev"
$ApiBase = "/espectre/v1"

# ==================== 输出 ====================
function Line { param([string]$T = "") Write-Host $T }
function Ok   { param([string]$T) Write-Host "  [OK] $T" -ForegroundColor Green }
function Warn { param([string]$T) Write-Host "  [!]  $T" -ForegroundColor Yellow }
function Bad  { param([string]$T) Write-Host "  [x]  $T" -ForegroundColor Red }
function Info { param([string]$T) Write-Host "       $T" -ForegroundColor Gray }
function Head { param([string]$T)
    Line ("=" * 62)
    Line ("  " + $T)
    Line ("=" * 62)
}

# ==================== 配置读写 ====================
function Load-Cfg {
    $cfg = @{ a = ""; b = ""; a_mac = ""; b_mac = "" }
    if (Test-Path $CfgPath) {
        try {
            $raw = Get-Content $CfgPath -Raw -Encoding UTF8 | ConvertFrom-Json
            foreach ($k in @("a","b","a_mac","b_mac")) {
                $p = $raw.PSObject.Properties[$k]
                if ($p -and $p.Value) { $cfg[$k] = [string]$p.Value }
            }
        } catch { }
    }
    return $cfg
}

function Save-Cfg {
    param($Cfg)
    try {
        $Cfg | ConvertTo-Json -Depth 4 | Set-Content -Path $CfgPath -Encoding UTF8
    } catch { Warn "配置保存失败：$($_.Exception.Message)" }
}

# ==================== HTTP（用 HttpWebRequest，PS5.1 不支持 IWR -Method PATCH）====================
function Invoke-Rest {
    param(
        [string]$Ip,
        [string]$Path,
        [string]$Method = "GET",
        $Body = $null,
        [int]$TimeoutSec = 10
    )
    if (-not $Ip -or $Ip.Trim() -eq "") { throw "IP 为空" }
    $url = "http://{0}:{1}{2}{3}" -f $Ip.Trim(), $Port, $ApiBase, $Path
    $req = [System.Net.HttpWebRequest]::Create($url)
    $req.Method = $Method
    $req.Timeout = $TimeoutSec * 1000
    $req.ReadWriteTimeout = $TimeoutSec * 1000
    $req.KeepAlive = $false
    try { $req.Headers.Add("Origin", $Origin) } catch {}
    $req.Accept = "application/json"
    $req.UserAgent = "ESPectre-Demo/1.0"

    if ($null -ne $Body) {
        $json = if ($Body -is [string]) { $Body } else { $Body | ConvertTo-Json -Compress -Depth 6 }
        $bytes = [System.Text.Encoding]::UTF8.GetBytes($json)
        $req.ContentType = "application/json"
        $req.ContentLength = $bytes.Length
        $st = $req.GetRequestStream()
        $st.Write($bytes, 0, $bytes.Length)
        $st.Close()
    }

    try {
        $resp = $req.GetResponse()
    } catch [System.Net.WebException] {
        $ex = $_.Exception
        if ($ex.Response) {
            $code = [int]$ex.Response.StatusCode
            $sr = New-Object System.IO.StreamReader($ex.Response.GetResponseStream())
            $txt = $sr.ReadToEnd()
            $sr.Close()
            throw ("HTTP {0}: {1}" -f $code, $txt.Trim())
        }
        throw $ex.Message
    }

    $rd = New-Object System.IO.StreamReader($resp.GetResponseStream())
    $text = $rd.ReadToEnd()
    $rd.Close()
    $resp.Close()
    if ([string]::IsNullOrWhiteSpace($text)) { return $null }
    return ($text | ConvertFrom-Json)
}

function Test-Device {
    param([string]$Ip, [int]$TimeoutSec = 4)
    try {
        $null = Invoke-Rest -Ip $Ip -Path "/health" -TimeoutSec $TimeoutSec
        return $true
    } catch { return $false }
}

function Test-PortFast {
    param([string]$Ip, [int]$PortNum = $Port, [int]$TimeoutMs = 700)
    $c = New-Object System.Net.Sockets.TcpClient
    try {
        $ar = $c.BeginConnect($Ip, $PortNum, $null, $null)
        if ($ar.AsyncWaitHandle.WaitOne($TimeoutMs)) {
            try { $c.EndConnect($ar); return $true } catch { return $false }
        }
        return $false
    } catch { return $false } finally { $c.Close() }
}

function Pick-Field {
    param($Obj, [string[]]$Names, $Default = $null)
    if ($null -eq $Obj) { return $Default }
    foreach ($n in $Names) {
        $p = $Obj.PSObject.Properties[$n]
        if ($p -and $null -ne $p.Value -and "$($p.Value)".Trim() -ne "") { return $p.Value }
    }
    return $Default
}

function Get-DeviceInfo {
    param([string]$Ip)
    $info = [ordered]@{
        ip = $Ip; name = "?"; fw = "?"; ssid = "?"; channel = "?"; band = "?"
        rssi = $null; ready = $null; mode = "?"; target = "?"; threshold = $null; pps = $null
        mac = ""; alive = $false
    }
    try {
        $d = Invoke-Rest -Ip $Ip -Path "/device" -TimeoutSec 5
        $info.name = [string](Pick-Field $d @("name","device_name","hostname","model") "?")
        $info.fw   = [string](Pick-Field $d @("firmware","version","app_version","sw_version") "?")
    } catch { }
    try {
        $w = Invoke-Rest -Ip $Ip -Path "/wifi" -TimeoutSec 5
        $info.ssid    = [string](Pick-Field $w @("ssid") "?")
        $info.channel = [string](Pick-Field $w @("channel") "?")
        $info.band    = [string](Pick-Field $w @("band") "?")
        $info.rssi    = Pick-Field $w @("rssi_dbm","rssi") $null
    } catch { }
    try {
        $s = Invoke-Rest -Ip $Ip -Path "/sensing" -TimeoutSec 5
        $info.alive = $true
        $info.ready = Pick-Field $s @("ready") $null
        $info.mode  = [string](Pick-Field $s @("traffic_generator_mode") "?")
        $info.target = [string](Pick-Field $s @("traffic_generator_target_mac") "?")
        $info.threshold = Pick-Field $s @("threshold") $null
        $info.pps = Pick-Field $s @("csi_target_pps") $null
    } catch { }
    $info.mac = Get-MacOf $Ip
    return [PSCustomObject]$info
}

function Get-MacOf {
    param([string]$Ip)
    try {
        $n = Get-NetNeighbor -IPAddress $Ip -ErrorAction SilentlyContinue |
             Where-Object { $_.LinkLayerAddress -and $_.LinkLayerAddress -ne "00-00-00-00-00-00" } |
             Select-Object -First 1
        if ($n) { return ($n.LinkLayerAddress -replace "-", ":").ToLower() }
    } catch { }
    try {
        $txt = (arp -a $Ip) -join "`n"
        $m = [regex]::Match($txt, "([0-9a-fA-F]{2}[-:]){5}[0-9a-fA-F]{2}")
        if ($m.Success) { return ($m.Value -replace "-", ":").ToLower() }
    } catch { }
    return ""
}

# ==================== 网络发现 ====================
function Get-Subnets {
    $bases = @()
    try {
        $addrs = Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue |
                 Where-Object { $_.IPAddress -notlike "127.*" -and $_.IPAddress -notlike "169.254.*" }
        foreach ($a in $addrs) {
            $p = $a.IPAddress.Split(".")
            if ($p.Count -eq 4) { $bases += ("{0}.{1}.{2}." -f $p[0], $p[1], $p[2]) }
        }
    } catch {
        $txt = (ipconfig) -join "`n"
        foreach ($m in [regex]::Matches($txt, "IPv4[^:]*:\s*(\d+)\.(\d+)\.(\d+)\.(\d+)")) {
            $bases += ("{0}.{1}.{2}." -f $m.Groups[1].Value, $m.Groups[2].Value, $m.Groups[3].Value)
        }
    }
    return ($bases | Select-Object -Unique)
}

function Scan-Hosts {
    param([string]$Base, [int]$BatchSize = 64, [int]$TimeoutMs = 700)
    $found = @()
    $all = 1..254
    for ($i = 0; $i -lt $all.Count; $i += $BatchSize) {
        $chunk = $all[$i..([Math]::Min($i + $BatchSize - 1, $all.Count - 1))]
        $jobs = @()
        foreach ($n in $chunk) {
            $ip = "$Base$n"
            $c = New-Object System.Net.Sockets.TcpClient
            $ar = $c.BeginConnect($ip, $Port, $null, $null)
            $jobs += [PSCustomObject]@{ Ip = $ip; C = $c; Ar = $ar }
        }
        $deadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
        foreach ($j in $jobs) {
            $remain = [int](($deadline - [DateTime]::UtcNow).TotalMilliseconds)
            if ($remain -lt 0) { $remain = 0 }
            if ($j.Ar.AsyncWaitHandle.WaitOne($remain)) {
                try { $j.C.EndConnect($j.Ar); $found += $j.Ip } catch {}
            }
            $j.C.Close()
        }
    }
    return $found
}

function Find-Devices {
    param([switch]$Quiet)
    $subnets = Get-Subnets
    if ($subnets.Count -eq 0) {
        Bad "没有检测到局域网连接。先连上 WiFi 或网线。"
        return @()
    }
    $all = @()
    foreach ($b in $subnets) {
        if (-not $Quiet) { Info "扫描 $b* 的 62587 端口 ..." }
        $hits = Scan-Hosts -Base $b
        foreach ($h in $hits) {
            if (Test-Device -Ip $h) { $all += $h }
        }
    }
    $devices = @()
    foreach ($ip in ($all | Select-Object -Unique)) {
        $devices += (Get-DeviceInfo -Ip $ip)
    }
    return $devices
}

function Show-Devices {
    param($Devices)
    if ($Devices.Count -eq 0) { return }
    $i = 1
    foreach ($d in $Devices) {
        Line ""
        Line ("  [{0}] {1}    {2}" -f $i, $d.ip, $d.name)
        Info ("MAC {0}   固件 {1}" -f $(if ($d.mac) { $d.mac } else { "?" }), $d.fw)
        Info ("WiFi {0} / 信道 {1} / {2} / {3} dBm" -f $d.ssid, $d.channel, $d.band, $d.rssi)
        Info ("模式 {0} -> {1}    就绪 {2}    阈值 {3}    {4} pps" -f $d.mode, $d.target, $d.ready, $d.threshold, $d.pps)
        if ($null -ne $d.rssi) {
            $rv = [double]$d.rssi
            if ($rv -gt -25) { Warn ("RSSI {0} dBm 偏强（板子贴着热点），灵敏度会下降，拉开到 2-3 米" -f $rv) }
            elseif ($rv -lt -75) { Warn ("RSSI {0} dBm 偏弱，信号太远，噪声占比高" -f $rv) }
        }
        $i++
    }
}

# ==================== 设备分配 ====================
function Resolve-Pair {
    param($Cfg, [switch]$ForceScan)
    $a = $Cfg["a"]; $b = $Cfg["b"]
    $aOk = $a -and (Test-Device -Ip $a)
    $bOk = $b -and (Test-Device -Ip $b)

    if (-not $ForceScan -and $aOk -and $bOk) {
        return @($a, $b)
    }

    if (-not $ForceScan -and ($aOk -or $bOk)) {
        # 一块在线，一块不在，可能需要重新扫描（IP 变了）
        $found = Find-Devices
        if ($found.Count -ge 2) {
            $ips = @($found | ForEach-Object { $_.ip })
            if (-not $aOk -and $bOk) {
                $new = $ips | Where-Object { $_ -ne $b } | Select-Object -First 1
                if ($new) { $a = $new; $aOk = $true }
            } elseif ($aOk -and -not $bOk) {
                $new = $ips | Where-Object { $_ -ne $a } | Select-Object -First 1
                if ($new) { $b = $new; $bOk = $true }
            }
            $Cfg["a"] = $a; $Cfg["b"] = $b
            Save-Cfg $Cfg
        }
    }

    if ($aOk -and $bOk) { return @($a, $b) }

    # 需要完整扫描
    Line ""
    Info "正在扫描局域网查找设备（约 5-15 秒）..."
    $devices = Find-Devices
    Line ""
    if ($devices.Count -eq 0) {
        Bad "没有找到任何 ESPectre 设备。"
        Line ""
        Info "按顺序检查："
        Info "  1. 两块板是否都上电（板上电源灯亮）"
        Info "  2. 手机热点是否开着，且频段是 2.4GHz"
        Info "  3. 这台电脑是否连着同一个热点（不是别的 WiFi、不是校园网）"
        Info "  4. 热点是否开了「设备隔离 / 访客网络」—— 开了之后设备之间互不可见"
        Info "  5. 板子如果刚重启，等 20 秒再试"
        return $null
    }
    Show-Devices $devices
    Line ""

    if ($devices.Count -eq 1) {
        Warn "只找到 1 块板。双板功能需要两块。"
        $one = $devices[0].ip
        $pick = Read-Host "  把它登记为 A 还是 B？(a/b，回车取消)"
        $pick = $pick.Trim().ToLower()
        if ($pick -eq "a") { $Cfg["a"] = $one } elseif ($pick -eq "b") { $Cfg["b"] = $one } else { return $null }
        Save-Cfg $Cfg
        if ($Cfg["a"] -and (Test-Device $Cfg["a"]) -and $Cfg["b"] -and (Test-Device $Cfg["b"])) {
            return @($Cfg["a"], $Cfg["b"])
        }
        return $null
    }

    # 两块以上：按名字认，认不出就让用户选
    $nameA = "ESPectre S3 5cb4d5"
    $nameB = "ESPectre S3 0255d6"
    $ipA = ""; $ipB = ""
    foreach ($d in $devices) {
        if ($d.name -like "*5cb4d5*") { $ipA = $d.ip }
        elseif ($d.name -like "*0255d6*") { $ipB = $d.ip }
    }
    if (-not $ipA -and -not $ipB -and $devices.Count -eq 2) {
        Warn "无法按名字自动区分，请手动指定（回车取消）。"
        $ipA = (Read-Host ("  板 A 的 IP（候选: {0}）" -f (($devices | ForEach-Object { $_.ip }) -join ", "))).Trim()
        $ipB = ($devices | ForEach-Object { $_.ip } | Where-Object { $_ -ne $ipA } | Select-Object -First 1)
    }
    if ($ipA -and $ipB -and $ipA -ne $ipB) {
        $Cfg["a"] = $ipA; $Cfg["b"] = $ipB
        Save-Cfg $Cfg
        Ok ("登记完成：A={0}  B={1}" -f $ipA, $ipB)
        return @($ipA, $ipB)
    }
    return $null
}

# ==================== 动作 ====================
function Do-Check {
    Head "环境自检"
    $issues = 0

    # PowerShell 版本
    $psv = $PSVersionTable.PSVersion
    Ok ("PowerShell {0}" -f $psv)

    # 浏览器
    $browser = Find-Browser
    if ($browser) { Ok ("浏览器 {0}" -f $browser.Name) }
    else { Warn "没找到 Chrome / Edge，网页工具可能打不开"; $issues++ }

    # 网络
    $subnets = Get-Subnets
    if ($subnets.Count -gt 0) { Ok ("本机网段 {0}" -f ($subnets -join ", ")) }
    else { Bad "没有局域网连接"; $issues++ }

    # WiFi SSID / 频段
    try {
        $w = netsh wlan show interfaces 2>$null | Out-String
        $ssid = [regex]::Match($w, "SSID\s*:\s*(?!BSSID)([^\r\n]+)").Groups[1].Value.Trim()
        $ch = [regex]::Match($w, "(?:信道|Channel)\s*:\s*(\d+)").Groups[1].Value
        if ($ssid) {
            $chNum = 0
            [int]::TryParse($ch, [ref]$chNum) | Out-Null
            if ($chNum -ge 1 -and $chNum -le 14) { Ok ("WiFi {0} / 信道 {1}（2.4G，正确）" -f $ssid, $chNum) }
            elseif ($chNum -gt 14) { Bad ("WiFi {0} / 信道 {1}（5G，ESP32 连不上）" -f $ssid, $chNum); $issues++ }
            else { Info ("WiFi {0}（读不到信道）" -f $ssid) }
        } else { Warn "没连 WiFi 或读不到 SSID"; $issues++ }
    } catch { Warn "WiFi 状态读取失败" }

    # 外网（网页工具需要）
    if (Test-Internet) { Ok "能访问 espectre.dev（网页工具可用）" }
    else { Bad "访问不了 espectre.dev —— 网页监控页打不开，检查网络或换手机热点"; $issues++ }

    # 设备
    Line ""
    Info "检查两块板 ..."
    $devices = Find-Devices -Quiet
    if ($devices.Count -ge 2) {
        Ok ("找到 {0} 块板" -f $devices.Count)
        Show-Devices $devices
    } elseif ($devices.Count -eq 1) {
        Warn "只找到 1 块板，双板功能不可用"
        Show-Devices $devices
        $issues++
    } else {
        Bad "一块板都没找到"
        $issues++
    }

    Line ""
    if ($issues -eq 0) {
        Ok "全部就绪，可以开始演示。"
    } else {
        Warn ("有 {0} 处需要注意，见上面的 [x] / [!]" -f $issues)
    }
    return $issues
}

function Test-Internet {
    try {
        $req = [System.Net.HttpWebRequest]::Create("https://espectre.dev/")
        $req.Method = "HEAD"
        $req.Timeout = 8000
        $req.UserAgent = "ESPectre-Demo/1.0"
        $r = $req.GetResponse()
        $r.Close()
        return $true
    } catch { }
    try {
        $req2 = [System.Net.HttpWebRequest]::Create("https://espectre.dev/")
        $req2.Method = "GET"
        $req2.Timeout = 8000
        $r2 = $req2.GetResponse()
        $r2.Close()
        return $true
    } catch { return $false }
}

function Find-Browser {
    $cands = @(
        @{ Name = "Chrome"; Path = "$env:ProgramFiles\Google\Chrome\Application\chrome.exe" },
        @{ Name = "Chrome"; Path = "${env:ProgramFiles(x86)}\Google\Chrome\Application\chrome.exe" },
        @{ Name = "Chrome"; Path = "$env:LOCALAPPDATA\Google\Chrome\Application\chrome.exe" },
        @{ Name = "Edge";   Path = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe" },
        @{ Name = "Edge";   Path = "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe" }
    )
    foreach ($c in $cands) {
        if ($c.Path -and (Test-Path $c.Path)) { return [PSCustomObject]$c }
    }
    return $null
}

function Open-Url {
    param([string]$Url)
    $b = Find-Browser
    if ($b) {
        try {
            Start-Process -FilePath $b.Path -ArgumentList "--new-window", $Url | Out-Null
            return $b.Name
        } catch { }
    }
    try { Start-Process $Url | Out-Null; return "默认浏览器" } catch { return $null }
}

function Do-Status {
    param($Cfg)
    Head "两块板状态"
    $a = $Cfg["a"]; $b = $Cfg["b"]
    $rows = @()

    foreach ($pair in @(@("A", $a), @("B", $b))) {
        $tag = $pair[0]; $ip = $pair[1]
        if (-not $ip) {
            Line ("  板 {0}：未登记地址" -f $tag)
            Line ""
            continue
        }
        if (-not (Test-Device -Ip $ip)) {
            Bad ("板 {0}：{1} 连不上 —— 没上电，或热点重开后 IP 变了" -f $tag, $ip)
            Line ""
            continue
        }
        $d = Get-DeviceInfo -Ip $ip
        $rows += , @($tag, $d)
        Line ("  板 {0}   {1}   {2}" -f $tag, $d.ip, $d.name)
        Info ("MAC {0}" -f $(if ($d.mac) { $d.mac } else { "?" }))
        Info ("WiFi {0} / 信道 {1} / {2} / {3} dBm" -f $d.ssid, $d.channel, $d.band, $d.rssi)
        Info ("模式 {0} -> {1}" -f $d.mode, $d.target)
        Info ("就绪 ready={0}   阈值 {1}   {2} pps" -f $d.ready, $d.threshold, $d.pps)
        if ($d.rssi -ne $null -and ([double]$d.rssi -gt -25)) {
            Warn ("RSSI {0} dBm 偏强（板子几乎贴着热点），灵敏度会下降，建议拉开到 2-3 米" -f $d.rssi)
        } elseif ($d.rssi -ne $null -and ([double]$d.rssi -lt -75)) {
            Warn ("RSSI {0} dBm 偏弱，信号太远，噪声占比高" -f $d.rssi)
        }
        Line ""
    }

    if ($rows.Count -eq 2) {
        $d1 = $rows[0][1]; $d2 = $rows[1][1]
        if ("$($d1.channel)" -ne "$($d2.channel)") {
            Bad ("两块板信道不同（{0} vs {1}），直连会收不到，先让它们连同一个热点。" -f $d1.channel, $d2.channel)
        } else {
            Ok ("两块板同信道 {0}" -f $d1.channel)
        }
        $modes = @(@("$($d1.mode)", "$($d2.mode)") | Sort-Object -Unique)
        if ($modes.Count -eq 2 -and $modes[0] -eq "external" -and $modes[1] -eq "wifi_raw") {
            Ok "当前处于：双板直连（玩法 B）"
        } elseif ($modes.Count -eq 1 -and $modes[0] -eq "ping") {
            Ok "当前处于：并行模式（玩法 A）"
        } else {
            Warn ("当前处于：混合状态（{0}），建议先跑一次「切回并行」再重来" -f ($modes -join " / "))
        }
    } elseif ($rows.Count -eq 1) {
        Warn "只检测到一块板。"
    }
}

function Do-SwitchToB {
    param($Cfg)
    Head "切到双板直连（玩法 B）"
    $pair = Resolve-Pair -Cfg $Cfg
    if ($null -eq $pair) { return }
    $a = $pair[0]; $b = $pair[1]
    if ($a -eq $b) { Bad "两块板 IP 相同，配置有误。"; return }

    $dB = Get-DeviceInfo -Ip $b
    $dA = Get-DeviceInfo -Ip $a

    $mac = $Cfg["b_mac"]
    if (-not $mac -or $mac -notmatch "^([0-9a-f]{2}:){5}[0-9a-f]{2}$") { $mac = $dB.mac }
    if (-not $mac) {
        Warn "自动查不到板 B 的 MAC"
        $mac = (Read-Host "  手动输入板 B 的 MAC（形如 44:bd:8d:70:fb:08）").Trim().ToLower()
    }
    if ($mac -notmatch "^([0-9a-f]{2}:){5}[0-9a-f]{2}$") {
        Bad "MAC 格式不对：需要 6 组两位十六进制，用冒号分隔。"
        return
    }
    if ($dA.mac -and $mac -eq $dA.mac) { Bad "这是板 A 自己的 MAC，要填板 B 的。"; return }

    if ("$($dA.channel)" -ne "$($dB.channel)") {
        Warn ("两块板信道不同（A {0} / B {1}），直连大概率收不到。" -f $dA.channel, $dB.channel)
        if ((Read-Host "  仍然继续？(y/N)").Trim().ToLower() -ne "y") { Line "已取消。"; return }
    }

    Line ""
    Info ("板 A {0}  ->  wifi_raw，目标 {1}" -f $a, $mac)
    try {
        $null = Invoke-Rest -Ip $a -Path "/sensing" -Method "PATCH" -Body @{
            traffic_generator_mode = "wifi_raw"; traffic_generator_target_mac = $mac
        }
    } catch { Bad "板 A 设置失败：$($_.Exception.Message)"; return }

    Info ("板 B {0}  ->  external（只听不发）" -f $b)
    try {
        $null = Invoke-Rest -Ip $b -Path "/sensing" -Method "PATCH" -Body @{ traffic_generator_mode = "external" }
    } catch { Bad "板 B 设置失败：$($_.Exception.Message)"; return }

    $Cfg["a"] = $a; $Cfg["b"] = $b; $Cfg["b_mac"] = $mac; $Cfg["a_mac"] = $dA.mac
    Save-Cfg $Cfg

    Start-Sleep -Seconds 3
    $sA = Invoke-Rest -Ip $a -Path "/sensing"
    $sB = Invoke-Rest -Ip $b -Path "/sensing"
    Line ""
    Line ("  A={0}   B={1}   {2}" -f $sA.traffic_generator_mode, $sB.traffic_generator_mode,
        $(if ($sA.traffic_generator_mode -eq "wifi_raw" -and $sB.traffic_generator_mode -eq "external") { "[OK]" } else { "[x] 没生效，重跑一次" }))
    Line ""
    Info "下一步：清空房间，等 20 秒让两块板重新校准，再进去拍。"
    Info "看板 B 的 CSI accepted 是否在涨 —— 不涨 = MAC 填错，或两块不在同一信道。"
}

function Do-SwitchToA {
    param($Cfg)
    Head "切回并行模式（玩法 A）"
    $a = $Cfg["a"]
    if (-not $a -or -not (Test-Device -Ip $a)) {
        $pair = Resolve-Pair -Cfg $Cfg
        if ($null -eq $pair) { return }
        $a = $pair[0]; $b = $pair[1]
    } else { $b = $Cfg["b"] }

    Line ""
    Info ("板 A {0}  ->  ping / auto" -f $a)
    try { $null = Invoke-Rest -Ip $a -Path "/sensing" -Method "PATCH" -Body @{ traffic_generator_mode = "ping"; traffic_generator_target_mac = "auto" } }
    catch { Bad "板 A 设置失败：$($_.Exception.Message)"; return }

    if ($b -and (Test-Device -Ip $b)) {
        Info ("板 B {0}  ->  ping" -f $b)
        try { $null = Invoke-Rest -Ip $b -Path "/sensing" -Method "PATCH" -Body @{ traffic_generator_mode = "ping" } }
        catch { Warn "板 B 设置失败：$($_.Exception.Message)" }
        Start-Sleep -Seconds 3
        $sA = Invoke-Rest -Ip $a -Path "/sensing"
        $sB = Invoke-Rest -Ip $b -Path "/sensing"
        Line ""
        Line ("  A={0}   B={1}   {2}" -f $sA.traffic_generator_mode, $sB.traffic_generator_mode,
            $(if ($sA.traffic_generator_mode -eq "ping" -and $sB.traffic_generator_mode -eq "ping") { "[OK]" } else { "[x] 没生效" }))
    } else {
        $sA = Invoke-Rest -Ip $a -Path "/sensing"
        Line ""
        Line ("  A={0}   [OK]（板 B 未在线，已跳过）" -f $sA.traffic_generator_mode)
    }
    Line ""
    Info "两块板各自独立工作，等 20 秒校准后即可拍摄。"
}

# ==================== 打开网页 ====================
function Do-Open {
    param($Cfg, [string]$Kind)
    $ip = $Cfg["a"]
    if (-not $ip -or -not (Test-Device -Ip $ip)) {
        $pair = Resolve-Pair -Cfg $Cfg
        if ($null -eq $pair) { return }
        $ip = $pair[0]
    }
    $map = @{
        monitor = "/tools/monitor/"
        csi     = "/tools/csi-visualizer/"
        game    = "/tools/game/"
        theremin = "/tools/theremin/"
        settings = "/tools/device-settings/"
    }
    if (-not $map.ContainsKey($Kind)) { $Kind = "monitor" }
    $url = "https://espectre.dev{0}?target={1}" -f $map[$Kind], $ip
    Line ""
    Info ("打开 {0}" -f $url)
    Info "（一次只开一个工具页，设备最多同时接受 2 个客户端连接）"
    $b = Open-Url -Url $url
    if ($b) { Ok ("已用 {0} 打开" -f $b) } else { Bad "浏览器启动失败，请手动复制上面的地址" }
}

function Do-DemoReady {
    param($Cfg)
    Head "演示一键就绪"
    Line ""
    Info "步骤 1/4  检查浏览器与外网 ..."
    $b = Find-Browser
    if ($b) { Ok ("浏览器 {0}" -f $b.Name) } else { Warn "没找到 Chrome / Edge" }
    if (Test-Internet) { Ok "espectre.dev 可访问" } else { Bad "外网不可用，网页工具打不开"; return }

    Info "步骤 2/4  查找设备 ..."
    $pair = Resolve-Pair -Cfg $Cfg -ForceScan
    if ($null -eq $pair) { return }
    $a = $pair[0]; $b = $pair[1]
    Ok ("板 A {0}   板 B {1}" -f $a, $b)

    Info "步骤 3/4  统一为并行模式（玩法 A） ..."
    try {
        $null = Invoke-Rest -Ip $a -Path "/sensing" -Method "PATCH" -Body @{ traffic_generator_mode = "ping"; traffic_generator_target_mac = "auto" }
        $null = Invoke-Rest -Ip $b -Path "/sensing" -Method "PATCH" -Body @{ traffic_generator_mode = "ping" }
        Ok "两块板已设为 ping 模式"
    } catch { Warn "模式设置失败：$($_.Exception.Message)" }

    Info "步骤 4/4  打开两个监控窗口 ..."
    $b2 = Find-Browser
    if ($b2) {
        Start-Process -FilePath $b2.Path -ArgumentList "--new-window", ("https://espectre.dev/tools/monitor/?target={0}" -f $a) | Out-Null
        Start-Sleep -Milliseconds 1200
        Start-Process -FilePath $b2.Path -ArgumentList "--new-window", ("https://espectre.dev/tools/monitor/?target={0}" -f $b) | Out-Null
        Ok "已打开两个 Monitor 窗口（左 A、右 B）"
    }

    Line ""
    Ok "就绪。等约 20 秒校准完成（页面 ready 变绿）即可开拍。"
    Info "布局建议：手机热点在中间，两块板在两端，各距手机 2-3 米。"
}

# ==================== 菜单 ====================
function Show-Menu {
    Clear-Host
    Head "ESPectre 演示工具"
    Line ""
    Line "   1) 环境自检（换电脑后先跑这个）"
    Line "   2) 查找 / 登记设备"
    Line "   3) 查看两块板状态"
    Line "   4) 演示一键就绪（推荐）"
    Line ""
    Line "   5) 切到双板直连  (玩法 B)"
    Line "   6) 切回并行模式  (玩法 A)"
    Line ""
    Line "   7) 打开 Monitor        (实时运动曲线)"
    Line "   8) 打开 Motion Game    (幽灵飞行)"
    Line "   9) 打开 Motion Theremin(动作变音高)"
    Line "  10) 打开 CSI Visualizer (彩色信号曲线)"
    Line ""
    Line "   0) 退出"
    Line ""
    $cfg = Load-Cfg
    $aShow = if ($cfg["a"]) { $cfg["a"] } else { "未登记" }
    $bShow = if ($cfg["b"]) { $cfg["b"] } else { "未登记" }
    Info ("当前记录: A={0}  B={1}" -f $aShow, $bShow)
    Line ""
}

# ==================== 主流程 ====================
$cfg = Load-Cfg

switch ($Action.ToLower()) {
    "check"    { Do-Check | Out-Null }
    "scan"     { Head "查找设备"; $d = Find-Devices; if ($d.Count -eq 0) { Bad "没有找到设备" } else { Show-Devices $d; $pair = Resolve-Pair -Cfg $cfg; if ($pair) { Ok ("登记: A={0}  B={1}" -f $pair[0], $pair[1]) } } }
    "status"   { Do-Status -Cfg $cfg }
    "b"        { Do-SwitchToB -Cfg $cfg }
    "a"        { Do-SwitchToA -Cfg $cfg }
    "ready"    { Do-DemoReady -Cfg $cfg }
    "open"     { Do-Open -Cfg $cfg -Kind $Target }
    "menu" {
        while ($true) {
            Show-Menu
            $sel = Read-Host "  选择"
            Line ""
            switch ($sel.Trim()) {
                "1" { Do-Check | Out-Null; Read-Host "`n  回车继续" | Out-Null }
                "2" { Head "查找设备"; $d = Find-Devices; if ($d.Count -eq 0) { Bad "没有找到设备" } else { Show-Devices $d; $pair = Resolve-Pair -Cfg $cfg; if ($pair) { Ok ("登记: A={0}  B={1}" -f $pair[0], $pair[1]) } }; Read-Host "`n  回车继续" | Out-Null }
                "3" { Do-Status -Cfg $cfg; Read-Host "`n  回车继续" | Out-Null }
                "4" { Do-DemoReady -Cfg $cfg; Read-Host "`n  回车继续" | Out-Null }
                "5" { Do-SwitchToB -Cfg $cfg; Read-Host "`n  回车继续" | Out-Null }
                "6" { Do-SwitchToA -Cfg $cfg; Read-Host "`n  回车继续" | Out-Null }
                "7" { Do-Open -Cfg $cfg -Kind "monitor"; Read-Host "`n  回车继续" | Out-Null }
                "8" { Do-Open -Cfg $cfg -Kind "game"; Read-Host "`n  回车继续" | Out-Null }
                "9" { Do-Open -Cfg $cfg -Kind "theremin"; Read-Host "`n  回车继续" | Out-Null }
                "10" { Do-Open -Cfg $cfg -Kind "csi"; Read-Host "`n  回车继续" | Out-Null }
                "0" { return }
                default { if ($sel.Trim() -ne "") { Warn "无效选项" } }
            }
        }
    }
    default {
        Head "ESPectre 演示工具"
        Line ""
        Line "  用法:  powershell -ExecutionPolicy Bypass -File demo.ps1 -Action <命令>"
        Line ""
        Line "  -Action check             环境自检"
        Line "  -Action scan              查找并登记设备"
        Line "  -Action status            查看两块板状态"
        Line "  -Action ready             演示一键就绪"
        Line "  -Action b                 切到双板直连"
        Line "  -Action a                 切回并行模式"
        Line "  -Action open -Target monitor|game|theremin|csi|settings"
        Line ""
        Line "  不带参数运行即进入菜单模式。"
    }
}
