# Check WER / app-hang / crash events for the IME chain in the last 2 hours.
Get-WinEvent -FilterHashtable @{LogName='Application'; StartTime=(Get-Date).AddHours(-2)} -ErrorAction SilentlyContinue |
  Where-Object { ($_.ProviderName -match 'Error Reporting|Hang') -or ($_.Message -match 'pythonw|lingxi') } |
  Select-Object TimeCreated, ProviderName, Id -First 12 |
  Format-Table -AutoSize | Out-String -Width 200
