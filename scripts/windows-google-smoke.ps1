# Windows PowerShell -STA, disposable data only. No real account or network.
param([Parameter(Mandatory)][string]$Layout)
$ErrorActionPreference = 'Stop'
$env:FLOW_DATA_DIR = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
Add-Type -AssemblyName PresentationCore,PresentationFramework,WindowsBase
$asm = [Reflection.Assembly]::LoadFile((Resolve-Path "$Layout/FlowWorkspace.exe").Path)
$drive = $asm.GetType('Flow.GoogleDrive',$true)
$sync = $asm.GetType('Flow.GoogleSync',$true)
$static = [Reflection.BindingFlags]'NonPublic,Static'
$allowPhoto=$asm.GetType('Flow.GooglePane',$true).GetMethod('AllowedPhoto',$static)
if(!$allowPhoto.Invoke($null,@('https://lh3.googleusercontent.com/avatar'))){throw 'Lost public thumbnail support'}
foreach($url in 'http://lh3.googleusercontent.com/a','https://lh3.googleusercontent.com:443/a',
    'https://user@lh3.googleusercontent.com/a','https://lh3.googleusercontent.com.invalid/a',
    'https://test.invalid/a','https://%6ch3.googleusercontent.com/a','https://lh3.googleusercontent.com/a#fragment'){
    if($allowPhoto.Invoke($null,@($url))){throw 'Invalid avatar origin accepted'}
}
'PASS restricted Google thumbnail origin'
$private = [Reflection.BindingFlags]'NonPublic,Instance'
$read = $drive.GetMethod('Read',$static)
$grant = $asm.GetType('Flow.GooglePane',$true).GetMethod('CurrentGrant',$static)
$active = $read.Invoke($null,@('{"owner":"account-a","generation":"first","account":"account-a"}'))
$replaced = $read.Invoke($null,@('{"owner":"account-a","generation":"next"}'))
$revoked = $read.Invoke($null,@('{}'))
if (!$grant.Invoke($null,@($active,'account-a','first')) -or
    !$grant.Invoke($null,@($replaced,'account-a','next')) -or
    $grant.Invoke($null,@($active,'account-b','first')) -or
    $grant.Invoke($null,@($replaced,'account-a','first')) -or
    $grant.Invoke($null,@($revoked,'account-a','first')) -or
    $grant.Invoke($null,@($null,'account-a','first'))) { throw 'Stale consent or wrong account' }
'PASS shared sync grant, replacement, pause, sign-out and account isolation'
$defer=$asm.GetType('Flow.GooglePane',$true).GetMethod('CanDefer',$static)
$outage=[Activator]::CreateInstance($asm.GetType('Flow.GoogleSync+PreflightUnavailable',$true),$true)
if (!$defer.Invoke($null,@($outage,$true,'first',$false)) -or
    $defer.Invoke($null,@($outage,$false,'first',$false)) -or
    $defer.Invoke($null,@($outage,$true,$null,$false)) -or
    $defer.Invoke($null,@($outage,$true,'first',$true)) -or
    $defer.Invoke($null,@([Exception]::new('uncertain exchange'),$true,'first',$false))) {
    throw 'Only authorized preflight outages can defer sync'
}
'PASS voice host restart defers only an authorized preflight'
$callback = $drive.GetMethod('Callback',$static)
$address = '127.0.0.1:45120'
$header = "GET /?state=s&code=one%2Btwo HTTP/1.1`r`nHost: $address`r`n`r`n"
if ($callback.Invoke($null,@($header,$address,'s')) -cne 'one+two') { throw 'Expected valid callback' }
foreach ($bad in @($header.Replace('state=s','state=t'),$header.Replace('state=s','state=s&state=s'),
    $header.Replace('code=','code=x&code='),$header.Replace($address,'localhost'),
    $header.Replace('code=','error=denied&code='),$header.Replace('Host:',"Host: $address`r`nHost:"))) {
    if ($callback.Invoke($null,@($bad,$address,'s'))) { throw 'Accepted invalid callback' }
}
$denied=$false
try { $null=$callback.Invoke($null,@($header.Replace("code=one%2Btwo","error=access_denied"),$address,"s")) }
catch { $denied=$_.Exception.GetBaseException().Message -like '*access_denied*' }
if(!$denied){throw 'A matching denial must stop the authorization attempt'}
$device = [guid]::NewGuid().ToString().ToUpperInvariant()
$other = [guid]::NewGuid().ToString().ToUpperInvariant()
$report = '{"settings":[{"key":"sound_effects","available":true,"writable":true,"value":true},
    {"key":"history_retention","available":true,"writable":true,"value":"forever"},
    {"key":"double_tap_lock","available":true,"writable":false,"value":true},
    {"key":"sound_theme","available":true,"writable":true,"choices":["a","b"],"value":"a"}]}'
function New-Plan($text) {
    $data = $read.Invoke($null,@($text))
    $sync.GetConstructors($private)[0].Invoke(@($data))
}
function Read-PlanField($plan,$key) {
    $sync.GetField($key,$private).GetValue($plan)
}
$empty = $read.Invoke($null,@('{}'))
$check = $drive.GetMethod('CheckToken',$static)
$token = $read.Invoke($null,@('{"token_type":"Bearer","expires_in":300,"scope":"https://www.googleapis.com/auth/drive.appdata","access_token":"synthetic"}'))
if ($check.Invoke($null,@($token,$false)) -cne 'synthetic') { throw 'Expected app data scope' }
$token.scope = 'https://www.googleapis.com/auth/drive'
$rejected = $false
try { $check.Invoke($null,@($token,$false)) }
catch { $rejected = $_.Exception.GetBaseException().GetType().Name -eq 'SyncError' }
if (!$rejected) { throw 'Expanded Drive scope accepted' }
$records = [System.Collections.Generic.Dictionary[string,System.Collections.Generic.Dictionary[string,object]]]::new()
$merge = $sync.GetMethod('Merge',$private)
$first = New-Plan $report
$merge.Invoke($first,@($device,$empty,$records))
$outgoing = Read-PlanField $first Outgoing
if ($outgoing.edits.Count -ne 2 -or !$outgoing.edits.sound_effects.value.flag._0 -or $outgoing.edits.sound_theme.value.choice._0 -cne 'a') {
    throw 'Unexpected exported fields'
}
$records.Add('A',$outgoing)
$second = New-Plan ($report.Replace('"value":true','"value":false'))
$merge.Invoke($second,@($other,$empty,$records))
if (!(Read-PlanField $second Patch).sound_effects -or (Read-PlanField $second Publish)) { throw 'Failed initial cloud restore' }
$base = Read-PlanField $second Baseline
$changed = New-Plan ($report.Replace('"value":true','"value":false'))
$merge.Invoke($changed,@($other,$base,$records))
$next = Read-PlanField $changed Outgoing
if ($next.edits.sound_effects.seen.Count -ne 2 -or $next.edits.sound_effects.value.flag._0) { throw 'Failed local edit' }
$records.Add('B',$next)
$receive = New-Plan $report
$merge.Invoke($receive,@($device,$base,$records))
$patch = Read-PlanField $receive Patch
if (!$patch.ContainsKey('sound_effects') -or $patch.sound_effects -or $patch.Count -ne 1) { throw 'Failed return trip' }
$records.Add('duplicate',$next)
$rejected = $false
try { $merge.Invoke((New-Plan $report),@($device,$base,$records)) }
catch { $rejected = $_.Exception.GetBaseException().GetType().Name -eq 'SyncError' }
if (!$rejected) { throw 'Duplicate replica accepted' }
$pane = $asm.GetType('Flow.GooglePane',$true).GetConstructors($private)[0].Invoke(@())
$login = $pane.GetType().GetField('login',$private).GetValue($pane)
if ($login.IsEnabled -or $login.Content -cne 'Sign in with Google') { throw 'Expected isolated sign-in protection' }
Write-Output 'PASS Google callback checks, portable allowlist, two-device edits and restoration, duplicate protection and isolated UI'

# Use the real parser and pager with a deterministic page source, no network.
$failure=$drive.GetMethod('Failure',$static)
if ($failure.Invoke($null,@(400,'{"error":"invalid_grant","error_description":"private-marker"}')) -notlike 'invalid_grant.*') {throw 'Missing OAuth error category'}
if ($failure.Invoke($null,@(403,'{"error":{"message":"private-marker","errors":[{"reason":"private-marker"}]}}')) -like '*private-marker*') {throw 'Untrusted error leaked'}
$pages=$drive.GetMethod('Pages',$static)
$delegate=$pages.GetParameters()[0].ParameterType
$source=[System.Management.Automation.LanguagePrimitives]::ConvertTo([scriptblock]{
    param($page)
    if (!$page) {return $read.Invoke($null,@('{"files":[{"id":"one","version":"2"}],"nextPageToken":"a+b/="}'))}
    if ($page -cne 'a+b/=') {throw 'Pagination token changed'}
    return $read.Invoke($null,@('{"files":[{"id":"two","version":"7"}]}'))
},$delegate)
$listing=$pages.Invoke($null,@($source))
if($listing.Count -ne 2 -or $listing['two'] -ne '7'){throw 'Missing next page'}
foreach($badPage in @('{"files":[],"nextPageToken":"loop"}','{"files":[],"incompleteSearch":true}','{"files":[{"id":"a","version":"1"},{"id":"a","version":"2"}]}')){
    $reject=[System.Management.Automation.LanguagePrimitives]::ConvertTo([scriptblock]{param($page) return $read.Invoke($null,@($badPage))},$delegate)
    $blocked=$false
    try { $null=$pages.Invoke($null,@($reject)) } catch {$blocked=$_.Exception.GetBaseException().GetType().Name -eq 'SyncError'}
    if(!$blocked){throw 'Invalid listing accepted'}
}
'PASS paginated listings, incomplete and repeated page refusal, sanitized Google failures'
# Round trip through the real serializer to catch CLR array and number changes.
$serialize=$drive.GetMethod('Json',$static)
$include=$sync.GetMethod('IncludePrompts',$private)
$hostPatch=$sync.GetMethod('HostPatch',$private)
$sourceProfile='{"settings":[
 {"key":"dictation_processing.modes","available":true,"writable":true,"value":[
 {"name":"Docs","applications":["test"],"browser_hosts":["local.invalid"],"flow_style":"notes",
 "transformations":["lowercase","private-command"],"post_processing":{"enabled":true,"model":"private-model","prompt":"Use notes"},
 "replacements":[{"matched_phrase":"red","output":"blue","command":"private-hook"}],"vocabulary":["term"]}]},
 {"key":"typing_wpm","available":true,"writable":true,"value":43},
 {"key":"recording_duck_volume","available":true,"writable":true,"value":0.25}]}'
$destination='{"settings":[
 {"key":"dictation_processing.modes","available":true,"writable":true,"value":[
 {"name":"Local"},{"name":"Docs","transformations":["local-tool"],"post_processing":{"enabled":true,"model":"local-model"}}]},
 {"key":"typing_wpm","available":true,"writable":true,"value":35},
 {"key":"recording_duck_volume","available":true,"writable":true,"value":0.5}]}'
$records.Clear()
$from=New-Plan $sourceProfile
$include.Invoke($from,@($read.Invoke($null,@('{"Draft":"A\nB"}'))))
$merge.Invoke($from,@($device,$empty,$records))
$text=$serialize.Invoke($null,@((Read-PlanField $from Outgoing)))
if($text -match 'private-') {throw 'Private engine fields reached the replica'}
$records['A']=$read.Invoke($null,@($text))
$withoutDocs=$destination.Replace(',{"name":"Docs","transformations":["local-tool"],"post_processing":{"enabled":true,"model":"local-model"}}','')
$safe=New-Plan $withoutDocs
$merge.Invoke($safe,@($other,$empty,$records))
$ordered=$hostPatch.Invoke($safe,@())['dictation_processing.modes']
if($ordered[0].name -ne 'Docs' -or $ordered[1].name -ne 'Local'){throw 'Portable ordering failed'}
$destination=$destination.Replace('{"name":"Local"},{"name":"Docs"', '{"name":"Docs","applications":["test"],"browser_hosts":["local.invalid"]').Replace('"local-model"}}]', '"local-model"}},{"name":"Local"}]')
foreach ($unsafe in @(
    $destination.Replace('local.invalid','other.invalid').Replace('"enabled":true','"enabled":false'),
    $destination.Replace('["test"]','["another"]').Replace('["local-tool"]','[]')
)) {
    $guard=New-Plan $unsafe
    $merge.Invoke($guard,@($other,$empty,$records))
    $blocked=$false
    try { $null=$hostPatch.Invoke($guard,@()) } catch {
        $blocked=$_.Exception.GetBaseException().Message -like 'Sync paused. Review local commands*'
    }
    if(!$blocked){throw 'Remote routing reached a private command or provider'}
}
$to=New-Plan $destination
$include.Invoke($to,@($empty))
$merge.Invoke($to,@($other,$empty,$records))
$changes=$hostPatch.Invoke($to,@())
$modes=$changes['dictation_processing.modes']
if($modes.Count -ne 2 -or $modes[0].name -ne 'Docs' -or $modes[1].name -ne 'Local' -or
   $modes[0].flow_style -ne 'notes' -or (Read-PlanField $to Target)['mode/Docs'].style -ne 'notes' -or $modes[0].post_processing.enabled -or
   $modes[0].post_processing.model -ne 'local-model' -or $modes[0].post_processing.prompt -ne 'Use notes' -or
   $modes[0].transformations[1] -ne 'local-tool' -or $changes.typing_wpm -ne 43 -or $changes.recording_duck_volume -ne 0.25 -or
   $changes.ContainsKey('prompt/Draft') -or (Read-PlanField $to Target)['prompt/Draft'] -ne "A`nB") {throw 'Mode transfer or prompt isolation failed'}
$records['B']=Read-PlanField $to Outgoing
$restored=$read.Invoke($null,@($destination.Replace(':35',':43').Replace(':0.5',':0.25')))
$restored.settings[0]['value']=$modes
$restoredReport=$serialize.Invoke($null,@($restored))
$stable=New-Plan $restoredReport
$include.Invoke($stable,@($read.Invoke($null,@('{"Draft":"A\nB"}'))))
$merge.Invoke($stable,@($other,(Read-PlanField $to Baseline),$records))
if((Read-PlanField $stable Publish) -or (Read-PlanField $stable Patch).Count -ne 0) {throw 'Stable replica rewritten'}
$legacy=$read.Invoke($null,@($restoredReport))
$null=$legacy.settings[0].value[0].Remove('flow_style')
$upgrade=New-Plan ($serialize.Invoke($null,@($legacy)))
$sync.GetField("MigrateStyles",$private).SetValue($upgrade,$true)
$include.Invoke($upgrade,@($read.Invoke($null,@('{"Draft":"A\nB"}'))))
$merge.Invoke($upgrade,@($other,(Read-PlanField $to Baseline),$records))
if((Read-PlanField $upgrade Publish) -or $hostPatch.Invoke($upgrade,@())['dictation_processing.modes'][0].flow_style -ne 'notes') {
    throw 'Missing local style migration or unintended cloud write'
}
$clear=New-Plan ($serialize.Invoke($null,@($legacy)))
$include.Invoke($clear,@($read.Invoke($null,@('{"Draft":"A\nB"}'))))
$merge.Invoke($clear,@($other,(Read-PlanField $upgrade Baseline),$records))
if(!(Read-PlanField $clear Publish) -or (Read-PlanField $clear Outgoing).edits['mode/Docs'].value.mode._0.ContainsKey('style')) {
    throw 'Clearing an override after migration must restore the global style'
}
$edited=New-Plan ($restoredReport.Replace('Use notes','Keep it short'))
$include.Invoke($edited,@($read.Invoke($null,@('{"Draft":"New"}'))))
$merge.Invoke($edited,@($other,(Read-PlanField $to Baseline),$records))
$published=(Read-PlanField $edited Outgoing).edits
if($published['mode/Docs'].value.mode._0.style -ne 'notes' -or $published['prompt/Draft'].value.choice._0 -ne 'New') {throw 'Style lost on edit'}
$delete=New-Plan ($withoutDocs.Replace(':35',':43').Replace(':0.5',':0.25'))
$include.Invoke($delete,@($empty))
$merge.Invoke($delete,@($other,(Read-PlanField $to Baseline),$records))
$revisions=(Read-PlanField $delete Outgoing).edits
foreach($key in 'mode/Docs','prompt/Draft'){
    if(!$revisions.ContainsKey($key) -or $revisions[$key].ContainsKey('value') -or $revisions[$key].seen.Count -ne 2) {throw 'Missing deletion clock'}
}
$records['B']=Read-PlanField $delete Outgoing
$return=New-Plan ($sourceProfile.Replace(',"private-command"','').Replace('"enabled":true','"enabled":false'))
$include.Invoke($return,@($read.Invoke($null,@('{"Draft":"A\nB"}'))))
$merge.Invoke($return,@($device,(Read-PlanField $from Baseline),$records))
if((Read-PlanField $return Target).ContainsKey('prompt/Draft') -or $hostPatch.Invoke($return,@())['dictation_processing.modes'][0].name -ne 'Local') {throw 'Deletion did not reach source'}
'PASS portable modes, local-only preservation, ordering, numeric preferences, prompt edits and tombstones'

# Exercise the host lab gate and global style independently of mode metadata.
$styleReport='{"settings":[
 {"key":"labs.dictation_style","available":true,"writable":true,"value":false},
 {"key":"labs.dictation_style_choice","available":true,"writable":true,
  "choices":["polished","notes","casual","verbatim"],"value":"polished"}]}'
foreach($style in 'polished','notes','casual','verbatim') {
    $records.Clear()
    $export=New-Plan ($styleReport.Replace('"value":false','"value":true').Replace('"value":"polished"',('"value":"'+$style+'"')))
    $merge.Invoke($export,@($device,$empty,$records))
    $records['A']=Read-PlanField $export Outgoing
    $import=New-Plan $styleReport
    $merge.Invoke($import,@($other,$empty,$records))
    $patch=$hostPatch.Invoke($import,@())
    if(!$patch['labs.dictation_style'] -or (Read-PlanField $import Target)['labs.dictation_style_choice'] -ne $style) {
        throw 'Global writing style or its gate was lost'
    }
}
'PASS writing style lab and four global preset choices'
