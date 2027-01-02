# Exercise the actual workspace without a personal profile, network or microphone.
param([Parameter(Mandatory)][string]$Layout)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$exe=(Resolve-Path -LiteralPath "$Layout/FlowWorkspace.exe").Path
$base=[IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$qa=Join-Path $base ("Flow shell "+[guid]::NewGuid())
function Find-Item($label) {
    $w.FindFirst(4,[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$label))
}
function Wait-For($test,$label) {
    $until=[DateTime]::UtcNow.AddSeconds(12)
    while(!(& $test)) {
        if($p.HasExited -or [DateTime]::UtcNow -gt $until){throw "Missing $label"}
        Start-Sleep -Milliseconds 90
    }
}
function Invoke-ItemButton($label) {
    $button=Find-Item $label
    if(!$button.Current.IsEnabled){throw "Disabled $label"}
    $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Invoke-DialogButton($title,$action) {
    Wait-For {
        $script:dialog=[Windows.Automation.AutomationElement]::RootElement.FindAll(2,
            [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ProcessIdProperty,$p.Id)) |
            Where-Object {$_.Current.Name -ceq $title} | Select-Object -First 1
        if(!$dialog){
            $script:dialog=$w.FindAll(4,[Windows.Automation.PropertyCondition]::new(
                [Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Window)) |
                Where-Object {$_.Current.ProcessId -eq $p.Id -and $_.Current.Name -ceq $title} | Select-Object -First 1
        }
        $dialog -and $dialog.Current.IsEnabled
    } $title
    $button=$dialog.FindFirst(4,[Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::NameProperty,$action))
    if(!$button -or $button.Current.ProcessId -ne $p.Id){throw "Missing dialog action $action"}
    $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Go-ToPage($name) {
    Invoke-ItemButton $name
    Wait-For {$p.Refresh();$p.MainWindowTitle -eq "Flow $name"} $name
}
function Text-Value($label) {
    (Find-Item $label).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
}
try {
    $null=New-Item -ItemType Directory -Path $qa
    # HKCU redirection is process-local. Keep it out of the test runner and the user's workspace.
    $framework="$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319"
    $refs=@("PresentationCore","PresentationFramework","WindowsBase") | ForEach-Object { "/r:$framework/WPF/$_.dll" }
    & "$framework/csc.exe" /nologo @refs /r:System.Xaml.dll /r:System.Security.dll "/out:$qa\Scratch.exe" "$PSScriptRoot\..\tests\fixtures\WindowsScratchpad.cs"
    if($LASTEXITCODE){throw 'Scratchpad fixture build failed'}
    & "$qa\Scratch.exe" $exe
    if($LASTEXITCODE){throw 'Scratchpad restoration failed'}
    $env:FLOW_DATA_DIR="$qa\data"
    $env:FLOW_ENGINE_DIR="$qa\engine"
    $env:CODEX_HOME="$qa\codex"
    $env:USERPROFILE=$env:HOME=$qa
    $env:LOCALAPPDATA="$qa\Local"
    $env:APPDATA="$qa\Roaming"
    $null=New-Item -ItemType Directory -Path $env:APPDATA,$env:LOCALAPPDATA,"$qa\AppData\Roaming","$qa\AppData\Local"
    $env:Path="$env:WINDIR\system32;$env:WINDIR"
    foreach($variant in 'light','dark') {
        $env:FLOW_FIXTURE_THEME=$variant
        $p=Start-Process -FilePath $exe -ArgumentList home -PassThru
        Wait-For {$p.Refresh();$p.MainWindowHandle -and $p.MainWindowTitle -eq 'Flow Home'} 'Home'
        if(!$p.WaitForInputIdle(10000)){throw 'Workspace not ready'}
        Wait-For {
            $p.Refresh()
            $script:w=[Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
            if($w.Current.ProcessId -ne $p.Id){throw 'Unexpected window owner'}
            Find-Item 'Search settings'
        } 'sidebar'
        Invoke-ItemButton 'Finish setting up this PC'
        Invoke-DialogButton 'Finish setting up this PC' 'Show details'
        Invoke-DialogButton 'Computer Use permissions' 'Close'
        Wait-For {$w.Current.IsEnabled} 'return from permissions'
        foreach($mode in 'provider','reply-voice'){
            $signal=Start-Process $exe -ArgumentList $mode -PassThru
            if(!$signal.WaitForExit(6000) -or $signal.ExitCode){throw "Failed to open $mode"}
            if($mode -eq 'provider'){Invoke-DialogButton 'Default AI provider' 'Done'}
            else {Invoke-DialogButton 'Reply voice' 'Cancel'}
            Wait-For {$w.Current.IsEnabled} "return from $mode"
        }
        Invoke-ItemButton 'Use compact sidebar'
        Wait-For {(Find-Item 'Use regular sidebar') -and (Find-Item 'Labs') -and (Find-Item "What's new")} 'compact navigation'
        Invoke-ItemButton 'Use regular sidebar'
        Wait-For {Find-Item 'Use compact sidebar'} 'regular navigation'
        $filter=Text-Value 'Search settings'
        $filter.SetValue('scratch')
        Wait-For {$other=Find-Item 'Computer Use'; !(Find-Item Scratchpad).Current.IsOffscreen -and (!$other -or $other.Current.IsOffscreen)} 'filtered navigation'
        Go-ToPage Scratchpad
        Wait-For {Find-Item 'Scratchpad draft'} 'draft'
        $sample="Notebook $variant"
        (Text-Value 'Scratchpad draft').SetValue($sample)
        Go-ToPage Transforms
        (Text-Value 'Text to transform').SetValue('GREEN Notebook.')
        Wait-For {(Text-Value 'Transform result').Current.Value -ceq 'green notebook.'} 'lowercase'
        (Find-Item 'No final period').GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
        Wait-For {(Text-Value 'Transform result').Current.Value -ceq 'GREEN Notebook'} 'punctuation'
        Invoke-ItemButton Clear
        Wait-For {!(Text-Value 'Transform result').Current.Value} 'clear'
        Go-ToPage 'Writing styles'
        Wait-For {Find-Item 'Default style'} 'presets'
        Go-ToPage 'Google sync'
        Wait-For {Find-Item 'Account linking is unavailable in isolated test profiles.'} 'isolated sync'
        Go-ToPage Ask
        Go-ToPage 'Computer Use'
        Go-ToPage Scratchpad
        if((Text-Value 'Scratchpad draft').Current.Value -cne $sample){throw 'Draft lost on navigation'}
        (Text-Value 'Scratchpad draft').SetValue('')
        if(!$p.CloseMainWindow() -or !$p.WaitForExit(8000) -or $p.ExitCode){throw 'Workspace did not close cleanly'}
        "PASS $variant sidebar, draft retention, local transforms, styles, sync isolation and navigation"
    }
} finally {
    if($p -and !$p.HasExited){$p.Kill();$p.WaitForExit()}
    if((Resolve-Path -LiteralPath $qa).Path -ne $qa -or [IO.Path]::GetDirectoryName($qa) -ne $base.TrimEnd('\')){throw 'Unexpected test root'}
    Remove-Item -LiteralPath $qa -Recurse
}
