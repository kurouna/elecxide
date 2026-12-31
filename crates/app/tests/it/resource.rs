use std::process::Command;

/// 実行ファイルの版と、アイコンにある橙色の点の数を、Windows に尋ねる。
const ASK: &str = r"
$file = $env:PROGRAM
Add-Type -AssemblyName System.Drawing
$picture = [System.Drawing.Icon]::ExtractAssociatedIcon($file).ToBitmap()
$orange = 0
foreach ($x in 0..($picture.Width - 1)) { foreach ($y in 0..($picture.Height - 1)) {
    $c = $picture.GetPixel($x, $y)
    if ($c.R -gt 200 -and $c.G -gt 70 -and $c.G -lt 150 -and $c.B -lt 80) { $orange++ }
} }
$info = (Get-Item $file).VersionInfo
Write-Output $info.ProductName $info.ProductVersion $info.FileVersion $orange
";

/// 手で書いた資源を、Windows が読める。
#[test]
fn windows_reads_the_version_and_the_icon() {
    let mut command = Command::new("powershell");
    command.args(["-NoProfile", "-Command", ASK]).env("PROGRAM", env!("CARGO_BIN_EXE_elecxide"));
    let output = command.output().expect("powershell");
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    let lines: Vec<_> = said.lines().collect();
    let version = env!("CARGO_PKG_VERSION");
    let [name, product, file, orange] = lines[..] else { panic!("{output:?}") };
    assert_eq!([name, product, file], ["elecxide", version, version]);
    // アイコンが無ければ、Windows は橙色の無いものを代わりに出す
    assert!(orange.parse::<usize>().expect("count") > 20, "{orange}");
}
