# 一次性状态检查：IME 进程链 + 活跃管道名
tasklist /FI "IMAGENAME eq pythonw.exe" /FO LIST | Select-String "PID|映像"
tasklist /FI "IMAGENAME eq lingxi-server.exe" /FO LIST | Select-String "PID|映像"
"--- pipes ---"
[IO.Directory]::GetFiles("\\.\pipe\") |
  Where-Object { $_ -match 'PIME|lingxi' }
