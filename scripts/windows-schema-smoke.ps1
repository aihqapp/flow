# Windows PowerShell. Synthetic Swift Codable records only. No account, CLI or network.
param([Parameter(Mandatory)][string]$Layout)
$ErrorActionPreference='Stop'
$assembly=[Reflection.Assembly]::LoadFile((Resolve-Path "$Layout/FlowWorkspace.exe").Path)
$static=[Reflection.BindingFlags]'Static,NonPublic'
$parse=$assembly.GetType('Flow.GoogleDrive',$true).GetMethod('Read',$static)
$audit=$assembly.GetType('Flow.GoogleSync',$true).GetMethod('Audit',$static)
$records=[System.Collections.Generic.Dictionary[string,System.Collections.Generic.Dictionary[string,object]]]::new()
$a=[guid]::NewGuid().ToString().ToUpperInvariant()
$b=[guid]::NewGuid().ToString().ToUpperInvariant()
$first=@"
{"device":"$a","format":2,"deviceLabs":["labs.example"],"edits":{
 "sound_effects":{"value":{"flag":{"_0":true}},"seen":{"$a":1}},
 "ui_language":{"value":{"unset":{}},"seen":{"$a":2}},
 "prompt/Private":{"value":{"choice":{"_0":"Secret body"}},"seen":{"$a":1}},
 "modeOrder":{"value":{"list":{"_0":["Private mode"]}},"seen":{"$a":1}},
 "mode/Private mode":{"value":{"mode":{"_0":{"name":"Private mode","neutral":false,"promptRewrite":false,
 "instructions":"Private instructions","applications":[],"hosts":[],"transformations":["lowercase"],
 "corrections":[{"matched_phrase":"from","output":"to"}],"vocabulary":[{"term":"test","sounds_like":[]}]}}},"seen":{"$a":1}}
},"oldFlowV1":{"words":42,"audioMs":12},
"usage":{"source":"$a","day":3,"total":{"words":9,"dictations":1,"audioMs":12000},
"today":{"words":2,"dictations":1,"audioMs":12000},"accuracy":{"percent":99,"measuredAt":1700000000000}}}
"@
$second=@"
{"device":"$b","format":2,"edits":{
 "sound_effects":{"value":{"flag":{"_0":false}},"seen":{"$b":1}},
 "prompt/Private":{"seen":{"$a":1,"$b":1}},
 "mode/Private mode":{"seen":{"$b":1,"$a":1}}
},"usage":{"source":"$a","day":4,"total":{"words":9,"dictations":1,"audioMs":12000},
"today":{"words":0,"dictations":0,"audioMs":0}}}
"@
function Read-Summary {
    $result=$audit.Invoke($null,@($records))
    if ($result -match "Private|Secret|$a|$b|1700000000000") { throw 'Audit disclosed data' }
    return $result
}
$records['one']=$parse.Invoke($null,@($first))
$summary=Read-Summary
if ($summary -notlike '*Settings 3*Windows allowlist 1*Prompts 1*Modes 1*Deletions 0*Home sources 1*Legacy totals 1*Conflicts 0') { throw 'Incorrect single replica' }
$records['two']=$parse.Invoke($null,@($second))
$totals=$assembly.GetType('Flow.GoogleSync',$true).GetMethod('Totals',$static)
$combined=$totals.Invoke($null,@($records))
if($combined.words -ne 51 -or $combined.audioMs -ne 12012 -or $combined.dictations -ne 1) { throw 'Repeated source counted twice' }
$records['two']=$parse.Invoke($null,@($second.Replace('"source":"'+$a+'"','"source":"'+$b+'"')))
$combined=$totals.Invoke($null,@($records))
if($combined.words -ne 60 -or $combined.audioMs -ne 24012 -or $combined.dictations -ne 2) { throw 'Independent sources not summed' }
$records['two']=$parse.Invoke($null,@($second))
if ((Read-Summary) -notlike '*Prompts 0*Modes 0*Deletions 2*Home sources 1*Legacy totals 1*Conflicts 1') { throw 'Concurrent edits, deletion or usage deduplication failed' }
$records['two']=$parse.Invoke($null,@($second.Replace('false','true')))
if ((Read-Summary) -notlike '*Conflicts 0') { throw 'Equal concurrent writes conflict' }
$concurrent=$second.Replace("""$a"":1,""$b"":1","""$b"":1")
$records['two']=$parse.Invoke($null,@($concurrent))
if ((Read-Summary) -notlike '*Deletions 1*Conflicts 2') { throw 'Unseen prompt deletion silently won' }
$disagree=$second.Replace('"usage":','"oldFlowV1":{"words":43,"audioMs":12},"usage":')
$records['two']=$parse.Invoke($null,@($disagree))
$blocked=$false
try { $null=$totals.Invoke($null,@($records)) } catch { $blocked=$_.Exception.GetBaseException().GetType().Name -eq 'SyncError' }
if(!$blocked){throw 'Ambiguous legacy totals exported'}
if ((Read-Summary) -notlike '*Legacy totals 2*Conflicts 2') { throw 'Conflicting old totals merged' }
$records.Remove('two') | Out-Null
foreach($invalid in @($first.Replace('lowercase','shell'),$first.Replace('"percent":99','"percent":101'),
    $first.Replace('"words":2','"words":10'),$first.Replace('"format":2','"format":1'),
    $first.Replace('"sound_effects"','"permissions"'),$first.Replace('"value":{"flag":{"_0":true}},',''),
    $first.Replace('Secret body',''),$first.Replace('"words":42','"words":0'),$first.Replace('"seen":{','"seen":{"invalid":1,'))) {
    $records['one']=$parse.Invoke($null,@($invalid))
    $rejected=$false
    try { $null=Read-Summary }
    catch { $rejected=$_.Exception.GetBaseException().Message -eq 'Read-only check failed. Invalid or unsupported v2 data.' }
    if (!$rejected) { throw 'Invalid replica accepted or unredacted error' }
}
'PASS read-only Mac v2 schema, vector clocks, settings, prompts, writing modes, deletion, Home metrics, conflicts and redaction'

# Windows sends one account-specific source, never its private history cursor.
$sync=$assembly.GetType('Flow.GoogleSync',$true)
$instance=[Reflection.BindingFlags]'Instance,NonPublic'
$ledger=$parse.Invoke($null,@('{}'))
$base=$parse.Invoke($null,@('{}'))
$report=$parse.Invoke($null,@('{"settings":[{"key":"sound_effects","available":true,"writable":true,"value":true}]}'))
$delta='{"since":1234,"id":17,"day":42,"total":{"dictations":1,"words":12,"audioMs":900},"today":{"dictations":1,"words":12,"audioMs":900}}'
$records.Clear()
function Submit-Usage($snapshot) {
    $candidate=$sync.GetConstructors($instance)[0].Invoke(@($report))
    $null=$sync.GetMethod('AddUsage',$instance).Invoke($candidate,@($ledger,$parse.Invoke($null,@($snapshot))))
    $null=$sync.GetMethod('Merge',$instance).Invoke($candidate,@($a,$base,$records))
    $out=$sync.GetField('Outgoing',$instance).GetValue($candidate)
    if ($out.usage.Count -ne 4 -or $out.usage.ContainsKey('id') -or $out.usage.ContainsKey('since')) { throw 'Private cursor leaked' }
    $records['windows']=$out
    $null=$audit.Invoke($null,@($records))
    return $sync.GetField('Publish',$instance).GetValue($candidate)
}
if (!(Submit-Usage $delta) -or $ledger.usageSince -ne 1234 -or $ledger.usageId -ne 17) {throw 'No local contribution'}
$source=$records.windows.usage.source
$emptyDelta=$delta.Replace(':1,',':0,').Replace(':12,',':0,').Replace(':900}',':0}')
if (Submit-Usage $emptyDelta) {throw 'Idle usage was republished'}
if (!(Submit-Usage ($delta.Replace(':17,',':18,').Replace(':42,',':43,')))) {throw 'Usage-only edit lost'}
$local=$records.windows.usage
if($local.source -ne $source -or $local.total.words -ne 24 -or $local.today.words -ne 12 -or $local.total.dictations -ne 2) {
    throw 'Incorrect Windows totals after date rollover'
}
'PASS Windows usage contribution, stable source, private cursor, idempotent replay and day rollover'

# A completed reading is a contribution even before the first dictation.
$ledger=$parse.Invoke($null,@('{"accuracy":{"percent":97,"measuredAt":1700000000001,"transcript":"must stay local"}}'))
$records.Clear()
function Submit-Score {
    $candidate=$sync.GetConstructors($instance)[0].Invoke(@($report))
    $null=$sync.GetMethod('AddUsage',$instance).Invoke($candidate,@($ledger,$parse.Invoke($null,@($emptyDelta))))
    $null=$sync.GetMethod('Merge',$instance).Invoke($candidate,@($a,$base,$records))
    $out=$sync.GetField('Outgoing',$instance).GetValue($candidate)
    if ($out.usage.Count -ne 5 -or $out.usage.accuracy.Count -ne 2 -or $out.usage.total.dictations -ne 0) {
        throw 'Unexpected accuracy payload'
    }
    $records['windows']=$out
    $null=$audit.Invoke($null,@($records))
    return $sync.GetField('Publish',$instance).GetValue($candidate)
}
if (!(Submit-Score) -or (Submit-Score)) { throw 'Accuracy-only publication or retry failed' }
$records['mac']=$parse.Invoke($null,@($first.Replace($a,$b).Replace('1700000000000','1700000000002')))
if ($totals.Invoke($null,@($records)).accuracy.percent -ne 99) { throw 'Newer Mac score missed' }
$ledger.accuracy=$parse.Invoke($null,@('{"percent":84,"measuredAt":1700000000003}'))
if (!(Submit-Score) -or $totals.Invoke($null,@($records)).accuracy.percent -ne 84) { throw 'Newer Windows score missed' }
'PASS score-only sync, idempotent replay and latest Mac or Windows measurement'

# Simulate a failed connection before the first upload. A new grant must
# retain the cursor and source but must not publish the old measurement.
$pane=$assembly.GetType('Flow.GooglePane',$true)
$bind=$pane.GetMethod('BindAccuracy',$static)
$clear=$pane.GetMethod('ClearPendingScore',$static)
$reading=$parse.Invoke($null,@('{"owner":"test","generation":"A","score":{"percent":88,"measuredAt":100}}'))
$ledger=$parse.Invoke($null,@('{}'))
$records.Clear()
$null=$bind.Invoke($null,@($ledger,$reading,'test','A'))
$candidate=$sync.GetConstructors($instance)[0].Invoke(@($report))
$null=$sync.GetMethod('AddUsage',$instance).Invoke($candidate,@($ledger,$parse.Invoke($null,@($emptyDelta))))
$source=$ledger.localUsage.source
$null=$clear.Invoke($null,@($ledger))
if (!$source -or $ledger.ContainsKey('accuracy') -or $ledger.localUsage.ContainsKey('accuracy')) { throw 'Pending score persisted' }
$null=$sync.GetMethod('Merge',$instance).Invoke($candidate,@($a,$base,$records))
if ($sync.GetField('Outgoing',$instance).GetValue($candidate).usage.accuracy.percent -ne 88) { throw 'Authorized score was lost' }
foreach($owner in 'test','different') {
    $ledger['accuracy']=$reading.score
    $ledger.localUsage['accuracy']=$reading.score
    $null=$bind.Invoke($null,@($ledger,$reading,$owner,'B'))
    if ($ledger.localUsage.source -ne $source -or $ledger.usageId -ne 17 -or $ledger.localUsage.ContainsKey('accuracy') -or $ledger.ContainsKey('accuracy')) {
        throw 'Authorization change leaked score or discarded retry identity'
    }
}
'PASS failed upload, score revocation, replacement grant and stable usage cursor'
