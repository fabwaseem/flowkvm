# Distribution: where FlowKVM is published

## Repositories

| Repository | Visibility | Holds |
|---|---|---|
| `fabwaseem/flowkvm-src` | private | All source code, CI, the release pipeline |
| [`fabwaseem/flowkvm`](https://github.com/fabwaseem/flowkvm) | public | Releases (installers, update manifest `latest.json`), the user README, the website (`site/`, GitHub Pages) and the Scoop bucket (`bucket/`) |

Installed copies, the website, Scoop, winget and Chocolatey all download from the public
repository, so its name must stay `fabwaseem/flowkvm`. The release workflow here builds and
publishes into it. That needs one secret in this (private) repository:

- **`RELEASE_TOKEN`**: a [fine-grained personal access token](https://github.com/settings/personal-access-tokens/new)
  with *Repository access: only `fabwaseem/flowkvm`* and *Permissions → Contents: Read and
  write*. Add it under Settings → Secrets and variables → Actions. Without it, releases stop
  with a clear error and nothing is published.

To edit the website, change `site/` in the public repository; its own workflow deploys it.

The full checklist of platforms, with what is done and what is left, is in
[PLATFORMS.md](PLATFORMS.md).

Every push to `main` that passes CI releases a new version on GitHub (see
[CONTRIBUTING.md](../CONTRIBUTING.md#releases-maintainers)). The **Publish** workflow
(`.github/workflows/publish.yml`) then sends that version to each package manager. A channel
whose secret is missing is skipped with a notice, never an error, so channels can be switched on
one at a time.

| Channel | Status | Automated after setup | What you do once |
|---|---|---|---|
| GitHub Releases | Live | Yes (CI) | Nothing |
| In-app updates | Live | Yes | Nothing |
| Website: https://fabwaseem.github.io/flowkvm/ | Live | Yes (`pages.yml` in the public repository; always shows the newest release) | Nothing |
| Scoop (bucket in the public repo) | Live | Yes (CI updates `bucket/flowkvm.json` there) | Nothing |
| winget | First version submitted: [microsoft/winget-pkgs#492506](https://github.com/microsoft/winget-pkgs/pull/492506) | Yes, with `WINGET_TOKEN` | Accept the CLA on that PR; add the token |
| Chocolatey | 0.3.1 in moderation; 0.4.0 waits for it | Yes (`CHOCO_API_KEY` is set) | Once 0.3.1 is approved, run **Actions → Publish** for the newest version |
| SourceForge: https://sourceforge.net/projects/flowkvm/ | Live | Yes (SourceForge's own GitHub sync) | Done |
| UniGetUI, WingetUI-style front-ends | Automatic | Yes | Nothing (they read winget, Scoop and Chocolatey) |
| Microsoft Store | Blocked on code signing | Partly | Code signing first, then a Partner Center account |
| AlternativeTo | Submitted, in the free review queue | Listing only | Done; add `AnjumLabs.FlowKVM` as its winget ID once winget approves it |
| Download sites (Softpedia, Uptodown…) | Not listed | Mostly (they track updates) | Submit once (list below) |

## winget

1. **Accept the Contributor License Agreement.** On
   [PR #492506](https://github.com/microsoft/winget-pkgs/pull/492506) a bot asks for it. Reply with
   the exact comment it shows, `@microsoft-github-policy-service agree`. Automated validation then
   runs. A moderator merges it, usually within a few days.
2. **Let CI submit every later version.**
   - [Create a classic token](https://github.com/settings/tokens/new?scopes=public_repo&description=FlowKVM%20winget)
     with only the `public_repo` scope. Fine-grained tokens can't open the pull request.
   - Add it in **Settings → Secrets and variables → Actions → New repository secret** as
     `WINGET_TOKEN`.

   The fork `fabwaseem/winget-pkgs`, which the action needs, already exists.

Users install with `winget install AnjumLabs.FlowKVM` and upgrade with `winget upgrade AnjumLabs.FlowKVM`.
The in-app updater keeps working for winget installs, because winget runs the same installer.

## Scoop

Nothing to do. CI updates `bucket/flowkvm.json` in the public repository after each release.

```powershell
scoop bucket add flowkvm https://github.com/fabwaseem/flowkvm
scoop install flowkvm
```

Scoop installs FlowKVM as a portable app (unpacked from the installer). The app detects this and
leaves updates to `scoop update flowkvm`, instead of installing a second copy.

## Chocolatey

1. Create an account at https://community.chocolatey.org and copy your API key from
   **Account → API Keys**.
2. Add it as the repository secret `CHOCO_API_KEY`.
3. Publish the current version right away: **Actions → Publish → Run workflow**, then enter the
   version, for example `0.3.0`. Later versions follow automatically.

Every version goes through Chocolatey's moderation: automatic validation and verification, plus a
human review for new packages. The first one can take a few days. While a version is waiting for that review,
Chocolatey refuses newer ones (`403 Forbidden` in the Publish run); push the newest version again
with **Actions → Publish → Run workflow** once the waiting one is approved. Users install with
`choco install flowkvm`. The package template lives in `packaging/chocolatey/`.

## SourceForge

1. Create a project named `flowkvm` at https://sourceforge.net/create/. You can import the GitHub
   project with https://sourceforge.net/p/import_project/github/.
2. In the project, go to **Admin → Tools → Files → GitHub integration**, connect GitHub and pick
   `fabwaseem/flowkvm`. New releases are copied automatically from then on. Releases published
   before you enable it need the one-time import.

## macOS signing and notarization

Mac builds are ad-hoc signed until these repository secrets exist; then every release is signed
with your Developer ID and notarized by Apple (no "unidentified developer" warning, and
Accessibility / Input Monitoring permissions survive updates):

| Secret | What it is |
|---|---|
| `APPLE_CERTIFICATE` | Your **Developer ID Application** certificate exported from Keychain Access as `.p12`, then base64-encoded (`base64 -i cert.p12 \| pbcopy`) |
| `APPLE_CERTIFICATE_PASSWORD` | The password you set when exporting the `.p12` |
| `APPLE_SIGNING_IDENTITY` | The certificate name, e.g. `Developer ID Application: Anjum Labs (TEAMID1234)` |
| `APPLE_ID` | Your Apple Account email |
| `APPLE_PASSWORD` | An app-specific password from account.apple.com → Sign-In and Security |
| `APPLE_TEAM_ID` | Your 10-character Team ID (developer.apple.com → Membership) |

## Microsoft Store

The Store accepts the existing EXE installer, but only if it is **Authenticode-signed** with a
certificate from a trusted CA. The Store does not sign EXE/MSI installers for you. So the order
is:

1. **Code signing.** A certificate in Anjum Labs' name (paid). SignPath Foundation's free
   programme was ruled out: its certificate shows SignPath Foundation as the publisher, and every
   release would need manual approval. Signing the installer in CI also removes the "Windows
   protected your PC" warning for everyone. Alternatively, an MSIX package is signed by the Store
   itself, which avoids buying a certificate for the Store listing only.
2. **Partner Center.** Register a Windows developer account at
   https://partner.microsoft.com/dashboard/registration (check the current individual fee).
   Reserve the name **FlowKVM**, then create an **EXE or MSI app**:
   - Package URL: the versioned GitHub release URL, e.g.
     `https://github.com/fabwaseem/flowkvm/releases/download/v0.3.0/FlowKVM_0.3.0_x64-setup.exe`.
   - Silent install switch: `/S`.
   - Category: Utilities & tools.
   - Privacy policy: FlowKVM collects nothing. A short policy page can go in `site/`.
3. **Automating Store updates** needs an Azure AD app registered to the Partner Center account. A
   Store job can then be added to `publish.yml` using the Microsoft Store submission API
   (`msstore` CLI). That job is not written yet because it can't be tested without the account.

## Download sites and directories

These list software by hand once. Many then track new versions from winget or GitHub by
themselves. Suggested category: Utilities / Networking / KVM.

| Site | Where to submit |
|---|---|
| AlternativeTo (listed as an alternative to Synergy, Mouse Without Borders, ShareMouse) | https://alternativeto.net/software/new/ |
| Softpedia | https://www.softpedia.com/user/submit.shtml |
| Uptodown | https://developer.uptodown.com |
| MajorGeeks | https://www.majorgeeks.com/content/page/submit_software.html |
| FileHorse | https://www.filehorse.com/submit-software/ |
| Neowin software news | https://www.neowin.net/news/submit |
| Product Hunt | https://www.producthunt.com/posts/new |
| SaaSHub / OpenAlternative | https://www.saashub.com/submit, https://openalternative.co/submit |
| Awesome lists | PRs to `Awesome-Windows/Awesome` (Utilities) and `rust-unofficial/awesome-rust` (Applications) |

Everything these forms ask for (descriptions in several lengths, categories, tags, links,
publisher details, logos, the screenshot list and answers to common questions) is in
[LISTING_KIT.md](LISTING_KIT.md). Use it for every site so all listings match.
