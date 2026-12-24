# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum

# The work drive of GitHub's Windows machines is ReFS, and the tests need NTFS.
if [ "$RUNNER_OS" = Windows ]; then
  echo 'ROOMIER_FIXTURES=C:\roomier-fixtures' >> "$GITHUB_ENV"
fi
