@echo off
rem 灵犀打字数据同步（Windows 侧）双击入口：.ps1 默认关联记事本，须经 cmd 包装
rem 传 ExecutionPolicy 才能跑。脚本本体见同目录 sync-win.ps1。
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0sync-win.ps1" menu
pause
