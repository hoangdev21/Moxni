#requires -Version 7.0
param([switch]$Live,[switch]$RiskTest)
# Interactive integration test. Uses only its own form and Moxni instance.
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
if (-not ('AgentTest' -as [type])) {
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class AgentTest {
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string cls,string title);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out int id);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern uint GetDpiForSystem();
 [DllImport("user32.dll")] public static extern bool GetWindowDisplayAffinity(IntPtr h,out int flag);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h,int id);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h,int m,IntPtr w,string s);
 [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW",ExactSpelling=true)] public static extern IntPtr ReadEdit(IntPtr h,int m,IntPtr w,System.Text.StringBuilder s);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,int m,IntPtr w,IntPtr l);
}
"@
}
function Get-TestPalette { [AgentTest]::FindWindow('Moxni.Palette.1','Moxni') }
function Wait-TestCondition([scriptblock]$Condition){
    $watch=[Diagnostics.Stopwatch]::StartNew()
    while($watch.ElapsedMilliseconds -lt 30000){
        [Windows.Forms.Application]::DoEvents()
        if (& $Condition) {return}
        Start-Sleep -Milliseconds 8
    }
    throw "Timed out waiting for $Condition"
}
function Get-TestResult {
    $buffer = [Text.StringBuilder]::new(2048)
    [void][AgentTest]::ReadEdit($answer,13,2048,$buffer)
    $buffer.ToString()
}
if ((Get-TestPalette) -ne 0) {throw 'Close Moxni before testing.'}
$fixture=[Windows.Forms.Form]::new()
$fixture.Text="MoxniFixture $PID"
$fixture.StartPosition='Manual'
$fixture.Location=[Drawing.Point]::new(15,15)
$fixture.ClientSize=[Drawing.Size]::new(460,180)
$edit=[Windows.Forms.TextBox]::new()
$edit.SetBounds(32,28,300,35)
$edit.AccessibleName='Tên'
$toggle=[Windows.Forms.CheckBox]::new()
$toggle.Text='Ghi nhớ'
$toggle.SetBounds(32,80,150,40)
$fixture.Controls.AddRange(@($edit,$toggle))
$button=[Windows.Forms.Button]::new()
$button.Text="Gửi"
$button.SetBounds(270,95,105,40)
$button.Tag=$false
$button.Add_Click({$button.Tag=$true})
$fixture.Controls.Add($button)
$p=$null
try {
    $fixture.Show()
    $fixture.Activate()
    Wait-TestCondition { [AgentTest]::GetForegroundWindow() -eq $fixture.Handle }
    $p=Start-Process -FilePath "$PSScriptRoot/../target/compact/moxni.exe" -PassThru -WindowStyle Hidden
    Wait-TestCondition { (Get-TestPalette) -ne 0 }
    $h=Get-TestPalette
    $ownerId=0
    [void][AgentTest]::GetWindowThreadProcessId($h,[ref]$ownerId)
    if ($ownerId -ne $p.Id) {throw 'Unexpected application'}
    [void][AgentTest]::PostMessage($h,32770,0,0)
    Wait-TestCondition { [AgentTest]::GetForegroundWindow() -eq $h }
    $field=[AgentTest]::GetDlgItem($h,10)
    $answer=[AgentTest]::GetDlgItem($h,11)
    if($Live){
        $scale=[AgentTest]::GetDpiForSystem()/96
        [void][AgentTest]::PostMessage($field,256,120,0)
        Start-Sleep -Milliseconds 350
        [void][AgentTest]::PostMessage($h,514,0,([int](390*$scale)+65536*[int](262*$scale)))
        Start-Sleep -Milliseconds 900
        $flag=0
        if(![AgentTest]::GetWindowDisplayAffinity($h,[ref]$flag) -or $flag -ne 17){throw "Live failed"}
    }
    if($RiskTest){
        [void][AgentTest]::SendMessage($field,12,0,'bấm Gửi')
        [void][AgentTest]::PostMessage($field,256,13,0)
        Wait-TestCondition { [AgentTest]::FindWindow("#32770","Moxni • Xác nhận") -ne 0 }
        $prompt=[AgentTest]::FindWindow("#32770","Moxni • Xác nhận")
        $dialogOwner=0
        [void][AgentTest]::GetWindowThreadProcessId($prompt,[ref]$dialogOwner)
        if ($dialogOwner -ne $p.Id -or $button.Tag){throw "Prompt not owned by Moxni or premature click"}
        [void][AgentTest]::PostMessage($h,786,42,0)
        Wait-TestCondition { [AgentTest]::FindWindow("#32770","Moxni • Xác nhận") -eq 0 }
        if ($button.Tag) {throw "Unexpected click after Esc"}
        Write-Output "Send blocked, confirmation displayed, Esc cancelled."
        [void][AgentTest]::PostMessage($h,16,0,0)
        [void]$p.WaitForExit(2500)
        return
    }
    $command='nhập Xin chào vào ô Tên rồi bật Ghi nhớ'
    [void][AgentTest]::SendMessage($field,12,0,$command)
    [void][AgentTest]::PostMessage($field,256,13,0)
    Wait-TestCondition { $edit.Text -eq 'Xin chào' -and $toggle.Checked }
    Wait-TestCondition { (Get-TestResult).Contains('bước có phản hồi') }
    if($Live){
        if(![AgentTest]::GetWindowDisplayAffinity($h,[ref]$flag) -or $flag -ne 17){throw "Live ended unexpectedly"}
        [void][AgentTest]::PostMessage($h,786,71,0)
    }
    Write-Output 'Automatic model loop, Unicode typing, checkbox and verification OK.'
    [void][AgentTest]::PostMessage($h,16,0,0)
    if (!$p.WaitForExit(2000)) {throw 'Exit failed'}
} catch {
    if ($answer) { $msg=Get-TestResult; if ($msg -notmatch 'PID \d+' -or $msg.Contains("PID $PID")){Write-Output $msg} }
    throw
} finally {
    if ($p -and !$p.HasExited) { $p.Kill(); $p.WaitForExit() }
    $fixture.Dispose()
}






