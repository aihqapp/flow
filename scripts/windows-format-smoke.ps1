# Windows PowerShell -STA. No network, provider, clipboard or microphone.
param([Parameter(Mandatory)][string]$Layout)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationCore,PresentationFramework,WindowsBase
$asm = [Reflection.Assembly]::LoadFile((Resolve-Path "$Layout/FlowWorkspace.exe").Path)
$type = $asm.GetType('Flow.FormattedReply',$true)
$render = $type.GetMethod('Render',[Reflection.BindingFlags]'Static,NonPublic')
$flags = [Reflection.BindingFlags]'Instance,NonPublic'
function Read-Reply([string]$Text) {
    $reply = $render.Invoke($null,@($Text))
    [pscustomobject]@{
        Reply = $reply
        Body = $type.GetField('Content',$flags).GetValue($reply)
        Speech = $type.GetProperty('Speech',$flags).GetValue($reply)
    }
}
$sample = @"
# How Flow works
**Bold** *italic* ~~done~~
| Feature | Use |
| --- | ---: |
| **Ask** | Review |
| Dictation | Capture ``text`` |
1. Open ``src/ask.rs``.
  - Nested
~~~sh
cargo test
~~~
[Docs](file:///fixture) and ![image](https://example.invalid/path)
<script>private()</script>
<https://example.invalid>
"@
$item = Read-Reply $sample
$expected = @('How Flow works','Bold italic done','Feature, Use','Ask, Review','Dictation, Capture text','Open src/ask.rs.','Nested','Docs and image') -join [char]10
if ($item.Speech -cne $expected) { throw "Unexpected speech in formatted test fixture" }
$blocks = @($item.Body.Blocks)
if ($blocks[0].FontSize -ne 23 -or $blocks[1].Inlines.FirstInline.FontWeight -ne [Windows.FontWeights]::Bold) { throw 'Missing heading or emphasis' }
if ($blocks[2].RowGroups[0].Rows.Count -ne 3 -or $blocks[2].RowGroups[0].Rows[1].Cells[1].Blocks.FirstBlock.TextAlignment -ne 'Right') { throw 'Table layout missing' }
if ($blocks[5].FontFamily.Source -ne 'Consolas') { throw 'Expected code block' }
foreach ($inline in $blocks[6].Inlines) {
    if ($inline -isnot [Windows.Documents.Run]) { throw 'Link or image was activated' }
}
$box = [Windows.Controls.RichTextBox]::new()
$box.IsReadOnly = $true
$box.Document.Blocks.Clear()
$box.Document.Blocks.Add($item.Body)
$box.Measure([Windows.Size]::new(260,600))
$box.Arrange([Windows.Rect]::new(0,0,260,600))
$box.UpdateLayout()
$box.SelectAll()
if (!$box.Selection.Text.Contains('cargo test') -or !$box.Selection.Text.Contains('Capture text')) { throw 'Selection lost content' }
$highlight = $type.GetMethod('Highlight',$flags)
$row = $blocks[2].RowGroups[0].Rows[0]
$initial = $row.Background
$highlight.Invoke($item.Reply,@($item.Speech.IndexOf('Feature')))
if ($row.Background -eq $initial) { throw 'Missing row highlight' }
$highlight.Invoke($item.Reply,@(-1))
if ($row.Background -ne $initial) { throw 'Sticky highlight' }
if ((Read-Reply "~~~sh`nsecret").Speech -ne 'The code is on screen.') { throw 'Unclosed code was spoken' }
if ((Read-Reply ('x' * 66000)).Speech.Length) { throw 'Oversize answer must be inert' }
if ((Read-Reply 'partial **unfinished').Speech -cne 'partial **unfinished') { throw 'Partial stream changed' }
if (!(Read-Reply "A|B`n---|---`na|b|last value").Speech.Contains('last value')) { throw 'Overflow text lost' }
$parity = Read-Reply @'
## Details ##

    run this silently
    preserve indentation

| Label | Count | Result |
| --- | ---: | --- |
| `` `a|b` `` | |
| URL | <https://example.invalid> | Ready |

* * *
'@
$parityExpected = @('Details','Label, Count, Result','`a|b`','URL, Ready') -join [char]10
if ($parity.Speech -cne $parityExpected) { throw 'Incorrect speech for code spans, indented code, or sparse tables' }
$parityBlocks = @($parity.Body.Blocks)
if ($parityBlocks[1].FontFamily.Source -ne 'Consolas' -or
    $parityBlocks[1].Inlines.FirstInline.Text -cne "run this silently`npreserve indentation" -or
    $parityBlocks[2].RowGroups[0].Rows[1].Cells.Count -ne 3 -or
    $parityBlocks[3].BorderThickness.Top -ne 1) { throw 'Missing code, empty table cells, or divider' }
$continuation = Read-Reply @'
1. First

    Important details.

       silent code within the list

Outside the list.

    silent code after the list
'@
$continuationExpected = @('First','Important details.','Outside the list.') -join [char]10
if ($continuation.Speech -cne $continuationExpected) { throw 'List continuation or indented code speech is incorrect' }
# Exercise the same preview and accepted-turn methods as live and restored chats.
# Never load the pane into a host window, which would start provider discovery.
$env:FLOW_DATA_DIR = [IO.Path]::GetTempPath()
$ask = $asm.GetType('Flow.AskPane',$true)
$pane = [Activator]::CreateInstance($ask)
$log = $ask.GetField('log',$flags).GetValue($pane)
$pending = $ask.GetField('pending',$flags).GetValue($pane)
$preview = $ask.GetMethod('RenderPreview',$flags)
$null = $pending.Append('**stream')
$preview.Invoke($pane,$null)
$null = $pending.Append('ing**')
$preview.Invoke($pane,$null)
$log.SelectAll()
if ($log.Selection.Text.Trim() -cne 'streaming') { throw 'Streaming preview duplicated or unformatted' }
$ask.GetMethod('ClearPreview',$flags).Invoke($pane,$null)
$accept = $ask.GetMethod('Accept',$flags)
$accept.Invoke($pane,@('question',$sample,$null))
$accept.Invoke($pane,@('follow up','**next answer**',$null))
$log.SelectAll()
if ($log.Selection.Text.Contains('streaming') -or !$log.Selection.Text.Contains('Capture text') -or
    !$log.Selection.Text.Contains('next answer') -or $log.Document.Blocks.Count -ne 4) { throw 'Incorrect chat continuation' }
if ($ask.GetField('spoken',$flags).GetValue($pane) -cne 'next answer') { throw 'Playback retained stale text' }
if (!$log.IsReadOnly -or !$log.IsDocumentEnabled) {throw 'Answer actions must work in a read-only transcript'}
$heading=$log.Document.Blocks.LastBlock.Blocks.FirstBlock.Inlines.FirstInline.Child
$copy=@($heading.Children | Where-Object { $_.Content -eq 'Copy' })
if($copy.Count -ne 1 -or !$copy[0].IsEnabled){throw 'Copy action unavailable'}
'PASS formatted Ask, selection, table alignment, speech filtering, inert links, passage tracking, preview and continuation'
