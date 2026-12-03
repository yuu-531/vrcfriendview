$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$contact = $env:VRCFRIENDVIEW_API_CONTACT
if ($contact -notmatch '^[!#-~]{3,128}$') { [Console]::WriteLine('contact'); exit }

[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$api = 'https://api.vrchat.cloud/api/1/'
$session = New-Object Microsoft.PowerShell.Commands.WebRequestSession
$userAgent = "vrcfriendview/$env:VRCFRIENDVIEW_VERSION $contact"
function Request-Device($endpoint, $body) {
    Invoke-WebRequest -UseBasicParsing -Method Post -Uri ($api + 'auth/device/' + $endpoint) -Body $body -ContentType 'application/json' -UserAgent $userAgent -WebSession $session -TimeoutSec 12 -MaximumRedirection 0
}
function Read-ApprovalError($failure) {
    $body = $failure.ErrorDetails.Message
    if (-not $body -and $failure.Exception.Response) {
        $stream = $failure.Exception.Response.GetResponseStream()
        if ($stream) {
            $reader = [IO.StreamReader]::new($stream)
            try { $body = $reader.ReadToEnd() } finally { $reader.Dispose() }
        }
    }
    return Get-ApprovalState $body
}
function Get-ApprovalState($body) {
    if ($body -match '\bauthorization_pending\b') { return 'pending' }
    if ($body -match '\bslow_down\b') { return 'slow' }
    return ''
}
function Sync-Friends {
    $pageSize = 50
    $wait = 60
    while ($true) {
        try {
            $entries = New-Object 'System.Collections.Generic.List[string]'
            foreach ($offline in @('false','true')) {
                for ($offset = 0; ; $offset += $pageSize) {
                    if ($offset -gt 7500) { throw 'Friend pagination limit' }
                    $uri = $api + "auth/user/friends?n=$pageSize&offset=$offset&offline=$offline"
                    $page = Invoke-WebRequest -UseBasicParsing -Method Get -Uri $uri -UserAgent $userAgent -WebSession $session -TimeoutSec 12 -MaximumRedirection 0
                    if (-not $page.Content.TrimStart().StartsWith('[')) { throw 'Unexpected friends response' }
                    $decoded = ConvertFrom-Json $page.Content
                    $friends = @($decoded | Where-Object { $_ -ne $null })
                    foreach ($friend in $friends) {
                        $user = [string]$friend.id
                        if ($user -notmatch '^usr_[a-zA-Z0-9-]{1,60}$') { continue }
                        $state = if ($offline -eq 'true') { 'offline' } else { 'online' }
                        if ($offline -eq 'false') {
                            $location = [string]$friend.location
                            if ($location -eq 'private') { $state = 'private' }
                            elseif ($location -match '^(wrld_[a-zA-Z0-9-]{1,60}):[^\s]+$') { $state = $Matches[1] }
                        }
                        $entries.Add("$state=$user")
                    }
                    Start-Sleep -Seconds 2
                    if ($friends.Count -lt $pageSize) { break }
                }
            }
            [Console]::WriteLine(('friends ' + ($entries -join ' ')).TrimEnd())
            $wait = 60
        } catch {
            $response = $_.Exception.Response
            $status = if ($response) { [int]$response.StatusCode } else { 0 }
            if ($status -in @(401,403)) {
                [Console]::WriteLine("http $status")
                return
            }
            [Console]::WriteLine('stale')
            $wait = [Math]::Min(900, $wait * 2)
            if ($response -and $status -eq 429) {
                $retryAfter = 0
                if ([int]::TryParse($response.Headers['Retry-After'], [ref]$retryAfter)) {
                    $wait = [Math]::Max($wait, $retryAfter)
                } else {
                    $retryDate = [DateTimeOffset]::MinValue
                    if ([DateTimeOffset]::TryParse($response.Headers['Retry-After'], [ref]$retryDate)) {
                        $wait = [Math]::Max($wait, [Math]::Ceiling(($retryDate - [DateTimeOffset]::UtcNow).TotalSeconds))
                    }
                }
            }
        }
        if ($wait -gt 86400) { return }
        Start-Sleep -Seconds ($wait + (Get-Random -Minimum 0 -Maximum 10))
    }
}
try {
    $null = Invoke-WebRequest -UseBasicParsing -Method Get -Uri ($api + 'config') -UserAgent $userAgent -WebSession $session -TimeoutSec 12 -MaximumRedirection 0
    $issued = (Request-Device 'code' '{}').Content | ConvertFrom-Json
    $approval = [Uri]::new([string]$issued.verificationUrlComplete)
    if ($approval.Scheme -ne 'https' -or $approval.Host -notin @('vrchat.com','www.vrchat.com') -or -not $approval.IsDefaultPort -or $approval.UserInfo) {
        throw 'Unexpected approval URL'
    }
    $deviceCode = [string]$issued.deviceCode
    $interval = [Math]::Max(3, [int]$issued.interval)
    $lifetime = [Math]::Min(900, [int]$issued.expiresIn)
    if (-not $deviceCode -or $deviceCode.Length -gt 2048 -or $lifetime -le 0) { throw 'Invalid device challenge' }

    Start-Process $approval.AbsoluteUri
    $elapsed = [Diagnostics.Stopwatch]::StartNew()
    $body = @{ deviceCode = $deviceCode } | ConvertTo-Json -Compress
    while (($elapsed.Elapsed.TotalSeconds + $interval) -lt $lifetime) {
        Start-Sleep -Seconds $interval
        try {
            $responseBody = (Request-Device 'status' $body).Content
            $result = $responseBody | ConvertFrom-Json
        } catch {
            $response = $_.Exception.Response
            if ($response -and [int]$response.StatusCode -eq 429) {
                $retryAfter = 0
                if ([int]::TryParse($response.Headers['Retry-After'], [ref]$retryAfter)) {
                    $interval = [Math]::Max($interval * 2, [Math]::Min(900, $retryAfter))
                } else {
                    $interval *= 2
                }
                continue
            }
            if ($response -and [int]$response.StatusCode -in @(400, 403, 409, 428)) {
                $state = Read-ApprovalError $_
                if ($state -eq 'slow') { $interval += 5 }
                if ($state) { continue }
            }
            throw
        }
        if ($result.error) {
            $state = Get-ApprovalState $responseBody
            if ($state -eq 'slow') { $interval += 5 }
            if ($state) { continue }
            throw 'Unexpected device approval response'
        }
        if ($result.user) {
            $user = (Invoke-WebRequest -UseBasicParsing -Method Get -Uri ($api + 'auth/user') -UserAgent $userAgent -WebSession $session -TimeoutSec 12 -MaximumRedirection 0).Content | ConvertFrom-Json
            $id = [string]$user.id
            if ($id -notmatch '^usr_[a-zA-Z0-9-]+$') { throw 'Missing user ID' }
            if ($result.user.id -and $result.user.id -ne $id) { throw 'Approved account mismatch' }
            $friends = @(
                foreach ($bucket in @("onlineFriends", "activeFriends", "offlineFriends")) {
                    $state = if ($bucket -eq "offlineFriends") { "offline" } else { "online" }
                    foreach ($friend in @($user.$bucket) | Select-Object -First 7500) {
                        if ($friend -is [string] -and $friend -match "^usr_[a-zA-Z0-9-]{1,60}$") { "$state=$friend" }
                    }
                }
            )
            [Console]::WriteLine(("approved $id " + ($friends -join " ")).TrimEnd())
            Sync-Friends
            exit
        }
    }
    [Console]::WriteLine('expired')
} catch {
    $response = $_.Exception.Response
    if ($response -and [int]$response.StatusCode -ge 400) {
        [Console]::WriteLine("http $([int]$response.StatusCode)")
    } else {
        [Console]::WriteLine('failed')
    }
}
