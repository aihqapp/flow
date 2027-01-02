# Offline authorization tests. Never open a window or dispatch an action.
param([Parameter(Mandatory)][string]$Layout)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName PresentationCore,PresentationFramework,WindowsBase
$asm=[Reflection.Assembly]::LoadFile((Resolve-Path "$Layout/FlowWorkspace.exe").Path)
$gate=$asm.GetType('Flow.ComputerPane',$true).GetMethod('ExactRoutine',[Reflection.BindingFlags]'NonPublic,Static')
function Assert-Routine([string]$Goal,[string[]]$Steps,[bool]$Allowed=$false) {
    $arguments=[object[]]::new(2)
    $arguments[0]=$Goal
    $arguments[1]=$Steps
    if ($gate.Invoke($null,$arguments) -ne $Allowed) { throw "Unexpected authorization for $Goal" }
}
$exact='Maximize window 1 then focus window 2'
$pair=@('maximize 1','focus 2')
Assert-Routine $exact $pair $true
Assert-Routine 'RESTORE 2, and then Focus 1' @('restore 2','focus 1') $true
Assert-Routine 'Do not maximize window 1, focus window 2' $pair
Assert-Routine 'Do not maximize window 1, focus window 2' @('maximize 1')
Assert-Routine 'If the app is ready, maximize window 1' @('maximize 1')
Assert-Routine 'Maximize window 1?' @('maximize 1')
Assert-Routine 'Maximize window 1 unless hidden' @('maximize 1')
Assert-Routine 'Focus 1 then do not maximize window 1' @('focus 1','maximize 1')
Assert-Routine $exact @('focus 2','maximize 1')
Assert-Routine $exact @('maximize 1','maximize 1','focus 2')
Assert-Routine $exact @('maximize 1','maximize 1')
Assert-Routine $exact @('maximize 1')
Assert-Routine $exact @('maximize 1','focus 3')
Assert-Routine 'Read window 1' @('read 1')
Assert-Routine 'Focus window 1' @('focus 1','focus 1')
Assert-Routine 'Focus window 1' @()
Assert-Routine ((@('focus 1')*33) -join ' then ') (@('focus 1')*33)
'PASS exact routine authorization, negation, ambiguity, count, order and scope'
