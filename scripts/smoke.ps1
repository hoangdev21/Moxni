param([string]$Profile='compact',[switch]$WithAI,[switch]$WithLive,[switch]$WithExcel)
$ErrorActionPreference='Stop'
if (-not ('MoxniTest' -as [type])) {
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class MoxniTest {
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string cls,string title);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out int id);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h,int id);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h,int m,IntPtr w,string s);
 [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW",ExactSpelling=true)] public static extern IntPtr ReadEdit(IntPtr h,int m,IntPtr w,System.Text.StringBuilder s);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,int m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h,int index);
 [DllImport("user32.dll")] public static extern bool GetWindowDisplayAffinity(IntPtr h,out int flag);
 [DllImport("user32.dll")] public static extern uint GetDpiForSystem();
 [StructLayout(LayoutKind.Sequential)] public struct Rect { public int left,top,right,bottom; }
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect rect);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
"@
}
function Find-MoxniWindow { [MoxniTest]::FindWindow('Moxni.Palette.1','Moxni') }
if ((Find-MoxniWindow) -ne 0) { throw 'Close Moxni before testing.' }
$exe = (Resolve-Path "$PSScriptRoot/../target/$Profile/moxni.exe").Path
$t = [Diagnostics.Stopwatch]::StartNew()
$p = Start-Process -FilePath $exe -PassThru -WindowStyle Hidden
try {
    do {
        $h = Find-MoxniWindow
        $pet=[MoxniTest]::FindWindow("Moxni.Pet","Moxni")
        if ($pet -ne 0 -and [MoxniTest]::IsWindowVisible($pet)) { break }
        Start-Sleep -Milliseconds 5
    } while ($t.ElapsedMilliseconds -lt 5000)
    $ms = $t.ElapsedMilliseconds
    $ownerId = 0
    [void][MoxniTest]::GetWindowThreadProcessId($h,[ref]$ownerId)
    if ($ownerId -ne $p.Id) {throw 'Window ownership mismatch'}
    [void]$p.WaitForInputIdle(2000)
    Start-Sleep -Milliseconds 200
    if (!$pet -or [MoxniTest]::IsWindowVisible($h)) {throw "Pet startup failed"}
    [void][MoxniTest]::PostMessage($pet,514,0,0)
    Start-Sleep -Milliseconds 150
    $edit = [MoxniTest]::GetDlgItem($h,10)
    $scale=[MoxniTest]::GetDpiForSystem()/96
    $initial=[MoxniTest+Rect]::new()
    [void][MoxniTest]::GetWindowRect($h,[ref]$initial)
    if ([math]::Abs($initial.bottom-$initial.top-56*$scale) -gt 1) {throw "Unexpected island height"}
    if (!$edit -or ![MoxniTest]::IsWindowVisible($h)) {throw 'Missing palette'}
    $buffer = [Text.StringBuilder]::new(2048)
    if ($WithLive) {
        # Screen-only session. Never send a question, activate audio or persist frames.
        [void][MoxniTest]::SetForegroundWindow($h)
        Start-Sleep -Milliseconds 150
        if ([MoxniTest]::GetForegroundWindow() -ne $h) {throw "Live requires foreground palette"}
        [void][MoxniTest]::PostMessage($edit,256,120,0)
        Start-Sleep -Milliseconds 290
        [void][MoxniTest]::ReadEdit($edit,13,2048,$buffer)
        if ($buffer.ToString() -ne "live") {throw "F9 failed"}
        if (![MoxniTest]::IsWindowVisible($h)) {throw "Palette hidden before Live"}
        [void][MoxniTest]::SetForegroundWindow($h)
        Start-Sleep -Milliseconds 100
        if ([MoxniTest]::GetForegroundWindow() -ne $h) {throw "Live requires foreground palette"}
        $scale = [MoxniTest]::GetDpiForSystem()/96
        $point = [int](390*$scale) + 65536*[int](262*$scale)
        [void][MoxniTest]::PostMessage($h,514,0,$point)
        Start-Sleep -Milliseconds 1100
        $flag = 0
        if (![MoxniTest]::GetWindowDisplayAffinity($h,[ref]$flag) -or $flag -ne 17) {throw "Live screen-only failed"}
        [void][MoxniTest]::PostMessage($h,786,71,0)
        Start-Sleep -Milliseconds 200
        if (![MoxniTest]::GetWindowDisplayAffinity($h,[ref]$flag) -or $flag -ne 0) {throw "Live stop failed"}
        Write-Output "Live screen-only started and stopped"
    }
    if($WithExcel){
        $answer=[MoxniTest]::GetDlgItem($h,11)
        [void][MoxniTest]::SendMessage($edit,12,0,'mở Excel, tạo bảng lớp 23CNTT2 gồm STT, MSSV, Họ tên')
        [void][MoxniTest]::PostMessage($edit,256,13,0)
        $timer=[Diagnostics.Stopwatch]::StartNew()
        do {
            Start-Sleep -Milliseconds 120
            [void][MoxniTest]::ReadEdit($answer,13,2048,$buffer)
            if($buffer.Length -gt 0){break}
        }while($timer.Elapsed.TotalSeconds -lt 100)
        Write-Output $buffer.ToString()
        if(!$buffer.ToString().Contains("Moxni_23CNTT2") -or !$buffer.ToString().Contains("STT | MSSV | Họ tên")){throw "Excel readback failed"}
        [void][MoxniTest]::PostMessage($h,16,0,0)
        [void]$p.WaitForExit(3000)
        return
    }
    [void][MoxniTest]::SendMessage($edit,12,0,'cài đặt')
    [void][MoxniTest]::PostMessage($edit,256,40,0)
    Start-Sleep -Milliseconds 280
    $full=[MoxniTest+Rect]::new()
    [void][MoxniTest]::GetWindowRect($h,[ref]$full)
    if ($full.top -ne $initial.top -or [math]::Abs($initial.left+$initial.right-$full.left-$full.right) -gt 1 -or $full.bottom -le $initial.bottom) {throw "Island expansion failed"}
    if ([MoxniTest]::GetWindowLong($h,-21) -ne 1) {throw 'Arrow navigation failed'}
    [void][MoxniTest]::SendMessage($edit,12,0,'mở Moxni__NoSuchApp__')
    [void][MoxniTest]::PostMessage($edit,256,13,0)
    Start-Sleep -Milliseconds 160
    [void][MoxniTest]::PostMessage($h,786,42,0)
    Start-Sleep -Milliseconds 300
    if (![MoxniTest]::IsWindowVisible($h)) {throw 'Esc did not stop agent'}
    [void][MoxniTest]::PostMessage($edit,256,27,0)
    Start-Sleep -Milliseconds 60
    [void][MoxniTest]::PostMessage($edit,256,27,0)
    Start-Sleep -Milliseconds 270
    $closed=[MoxniTest+Rect]::new()
    [void][MoxniTest]::GetWindowRect($h,[ref]$closed)
    if ($closed.bottom -ne $initial.bottom) {throw "Esc collapse failed"}
    [void][MoxniTest]::PostMessage($edit,256,27,0)
    Start-Sleep -Milliseconds 150
    if ([MoxniTest]::IsWindowVisible($h)) {throw "Esc failed"}
    Start-Sleep -Milliseconds 180
    if (![MoxniTest]::IsWindowVisible($pet)) {throw "Pet did not return"}
    $p.Refresh()
    $cpu = $p.TotalProcessorTime
    Start-Sleep -Seconds 2
    $p.Refresh()
    [pscustomobject]@{Profile=$Profile; Bytes=(Get-Item $exe).Length; VisibleMs=$ms; WorkingSetMiB=[math]::Round($p.WorkingSet64/1MB,2); PrivateMiB=[math]::Round($p.PrivateMemorySize64/1MB,2); PetCpuMs=($p.TotalProcessorTime-$cpu).TotalMilliseconds}
    [void][MoxniTest]::PostMessage($h,786,1,0)
    Start-Sleep -Milliseconds 150
    if (![MoxniTest]::IsWindowVisible($h)) {throw 'Reopen failed'}
    $answer = [MoxniTest]::GetDlgItem($h,11)
    if (!$answer) {throw 'No AI view'}

    [void][MoxniTest]::SendMessage($edit,12,0,'vision')
    [void][MoxniTest]::PostMessage($edit,256,13,0)
    Start-Sleep -Milliseconds 120
    [void][MoxniTest]::ReadEdit($answer,13,2048,$buffer)
    if (!$buffer.ToString().Contains('vision')) {throw 'Expected vision help without capture'}
    [void][MoxniTest]::PostMessage($edit,256,27,0)
    Start-Sleep -Milliseconds 120
    if ([MoxniTest]::IsWindowVisible($answer)) {throw 'Escape did not clear result'}
    if ($WithAI) {
        $timer = [Diagnostics.Stopwatch]::StartNew()
        [void][MoxniTest]::SendMessage($edit,12,0,'17 cộng 25 bằng bao nhiêu? Chỉ trả lời bằng số.')
        [void][MoxniTest]::PostMessage($edit,256,13,0)
        do {
            Start-Sleep -Milliseconds 100
            [void][MoxniTest]::ReadEdit($answer,13,2048,$buffer)
            if ($buffer.ToString().Contains('42')) { break }
        } while ($timer.Elapsed.TotalSeconds -lt 90)
        if (!$buffer.ToString().Contains('42')) {throw 'Vietnamese AI response failed'}
        Write-Output "Vietnamese AI result in $($timer.ElapsedMilliseconds) ms"
        $child = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id) AND Name='llama-server.exe'"
        if (!$child) {throw 'No managed llama.cpp process'}
        [void][MoxniTest]::SendMessage($edit,12,0,'ai Đếm từ 1 đến 300.')
        [void][MoxniTest]::PostMessage($edit,256,13,0)
        Start-Sleep -Milliseconds 200
        [void][MoxniTest]::PostMessage($edit,256,27,0)
        Start-Sleep -Milliseconds 850
        if (Get-Process -Id $child.ProcessId -ErrorAction SilentlyContinue) {throw 'Cancellation did not release llama.cpp'}
    }
    [void][MoxniTest]::PostMessage($h,16,0,0)
    if (!$p.WaitForExit(2000) -or $p.ExitCode -ne 0) {throw 'Exit failed'}
} finally {
    if (!$p.HasExited) { $p.Kill(); $p.WaitForExit() }
}












