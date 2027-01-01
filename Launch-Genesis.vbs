' SPDX-License-Identifier: AGPL-3.0-only
Option Explicit
Dim fso, shell, root, launcher
Set fso = CreateObject("Scripting.FileSystemObject")
Set shell = CreateObject("WScript.Shell")
root = fso.GetParentFolderName(WScript.ScriptFullName)
launcher = fso.BuildPath(root, "Start-Genesis-Latest.cmd")
If Not fso.FileExists(launcher) Then
  MsgBox "Genesis launcher is missing. Rebuild Genesis or use its browser fallback.", 16, "Genesis"
  WScript.Quit 1
End If
shell.Run Chr(34) & launcher & Chr(34), 0, False