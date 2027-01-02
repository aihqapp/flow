# Verify fresh-tab readback with synthetic identities and no app launch.
param([Parameter(Mandatory)][string]$Workspace)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationCore,PresentationFramework,WindowsBase,UIAutomationClient,UIAutomationTypes
$assembly = [Reflection.Assembly]::LoadFile((Resolve-Path -LiteralPath $Workspace).Path)
$notes = $assembly.GetType('Flow.NoteActions',$true)
$fresh = $notes.GetMethod('NewSelectedTab',[Reflection.BindingFlags]'Static,NonPublic')
$restored = [string[]]@('restored1','restored2')
$oneNew = [string[]]@('restored1','restored2','new')
if (!$fresh.Invoke($null,@($restored,$oneNew,'new'))) { throw 'Fresh selected tab was rejected.' }
if ($fresh.Invoke($null,@($restored,$oneNew,'restored1'))) { throw 'Previously restored tab was accepted.' }
if ($fresh.Invoke($null,@($restored,$restored,'restored2'))) { throw 'Unchanged tabs were accepted.' }
$replacement = [string[]]@('restored1','extra','new')
if ($fresh.Invoke($null,@($restored,$replacement,'new'))) { throw 'A restored tab was lost.' }
$twoNew = [string[]]@('restored1','restored2','extra','new')
if ($fresh.Invoke($null,@($restored,$twoNew,'new'))) { throw 'Multiple new tabs were accepted.' }
'PASS Notepad readback requires one new selected tab and all restored tabs'
