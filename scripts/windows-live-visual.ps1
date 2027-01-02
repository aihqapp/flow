# Two real Codex calls. Generate all pixels here and never read a window.
param([Parameter(Mandatory)][string]$Layout,[switch]$Live)
if (!$Live) { throw 'Supply -Live to allow provider usage on a generated fixture.' }
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$img=[Drawing.Bitmap]::new(640,300)
$g=[Drawing.Graphics]::FromImage($img)
$g.Clear([Drawing.Color]::White)
$g.FillEllipse([Drawing.Brushes]::Red,45,40,150,150)
$g.FillRectangle([Drawing.Brushes]::Blue,405,40,150,150)
$font=[Drawing.Font]::new('Arial',24)
$g.DrawString('Orchid',$font,[Drawing.Brushes]::Black,65,210)
$g.DrawString('Cobalt',$font,[Drawing.Brushes]::Black,415,210)
$stream=[IO.MemoryStream]::new()
$img.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
$png=[Convert]::ToBase64String($stream.ToArray())
$stream.Dispose();$g.Dispose();$font.Dispose();$img.Dispose()
function Invoke-Fixture($request) {
    $start=[Diagnostics.ProcessStartInfo]::new((Resolve-Path "$Layout/flow.exe").Path,'desktop')
    $start.UseShellExecute=$false
    $start.CreateNoWindow=$true
    $start.RedirectStandardInput=$true
    $start.RedirectStandardOutput=$true
    $start.RedirectStandardError=$true
    $start.EnvironmentVariables.Remove('CODEX_API_KEY')
    $p=[Diagnostics.Process]::Start($start)
    try {
        $p.StandardInput.WriteLine(($request|ConvertTo-Json -Depth 5 -Compress))
        $reply=$p.StandardOutput.ReadToEndAsync()
        if(!$p.WaitForExit(102000)){throw "Timeout"}
        $result=$reply.Result|ConvertFrom-Json
        if($result.event -ne $request.op){throw "Rejected $($request.op)"}
        $result
    } finally {if(!$p.HasExited){$p.Kill()};$p.Dispose()}
}
$v=Invoke-Fixture @{op='visual';share=$true;png=$png;question='Identify both shapes, colors, labels and their positions.'}
foreach($word in 'blue','red','circle','square','left','right','Cobalt','Orchid'){if($v.text -notmatch $word){throw "Missing $word"}}
'PASS real image, shapes, colors, labels and positions'
$w=Invoke-Fixture @{op='workflow';goal='Find the label under the blue shape in this window, then focus window 2.';share=$true;image=@{window=1;share=$true;png=$png}}
if(($w.steps -join '|') -ne 'Find Cobalt in 1|Focus 2'){throw "Unexpected workflow"}
'PASS image-grounded two-window plan'
