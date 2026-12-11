# Removes the local Dinamik Ada Sparse Package registration
Get-AppxPackage -Name "DynamicIsland.Desktop" -ErrorAction SilentlyContinue | Remove-AppxPackage
Write-Host "Dinamik Ada Sparse Package kaydi kaldirildi." -ForegroundColor Green
