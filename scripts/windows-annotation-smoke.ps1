# Run in Windows PowerShell -STA, using the packaged .NET Framework types.
param([Parameter(Mandatory)][string]$Layout)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationCore,PresentationFramework,WindowsBase
$asm = [Reflection.Assembly]::LoadFile((Resolve-Path "$Layout/FlowWorkspace.exe").Path)
$codec = $asm.GetType('Flow.Annotation',$true)
$read = $codec.GetMethod('Read',[Reflection.BindingFlags]'Static,NonPublic')
$encode = $codec.GetMethod('Encode',[Reflection.BindingFlags]'Static,NonPublic')
$inputImage = [Windows.Media.Imaging.BitmapSource]::Create(2,1,96,96,[Windows.Media.PixelFormats]::Bgra32,$null,[byte[]](0,0,255,0,0,255,0,255),8)
$png = [Windows.Media.Imaging.PngBitmapEncoder]::new()
$png.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($inputImage))
$stream = [IO.MemoryStream]::new()
$png.Save($stream)
$extra = [Text.Encoding]::ASCII.GetBytes('fixture-private-trailer')
$stream.Write($extra,0,$extra.Length)
$stream.Position = 0
$image = $read.Invoke($null,@($stream))
$output = $encode.Invoke($null,@($image))
if ([Text.Encoding]::ASCII.GetString($output).Contains('fixture-private-trailer')) { throw 'Unexpected trailer' }
$verified = $read.Invoke($null,@([IO.MemoryStream]::new($output)))
$rgb = [byte[]]::new(6)
$verified.CopyPixels($rgb,6,0)
if (($rgb -join ',') -ne '255,255,255,0,255,0') { throw 'Incorrect transparent pixel handling' }
foreach ($invalid in [byte[]]::new(12),[byte[]]::new(1048577),[byte[]]::new(28)) {
    try {
        $null = $read.Invoke($null,@([IO.MemoryStream]::new($invalid)))
        throw 'Invalid attachment accepted'
    } catch [IO.InvalidDataException] {}
}
'PASS annotation flattening, private trailer removal and invalid input rejection'

# Exercise the packaged pane without a real microphone or a browser session.
$env:FLOW_DATA_DIR = [IO.Path]::GetTempPath()
$type = $asm.GetType('Flow.ComputerPane',$true)
$pane = [Activator]::CreateInstance($type)
$flags = [Reflection.BindingFlags]'Instance,NonPublic'
$consent = $type.GetField('voiceConsent',$flags)
$prepare = $type.GetMethod('PrepareAnswer',$flags)
$consent.SetValue($pane,$true)
$prepare.Invoke($pane,@('finish the next page'))
if (!$consent.GetValue($pane)) { throw 'An ordinary follow-up ended the session' }
$prepare.Invoke($pane,@('  FiNiSh  '))
if ($consent.GetValue($pane)) { throw 'Typed Finish left automatic listening armed' }
'PASS typed Finish disarms Computer Use voice consent'
