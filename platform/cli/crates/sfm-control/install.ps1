$package = Join-Path $PSScriptRoot "../../sfm-propagate-changes"
& cargo install --path $package --bin sfm --locked --offline
exit $LASTEXITCODE