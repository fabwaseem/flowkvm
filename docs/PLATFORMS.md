# Where to list FlowKVM: checklist

Every place FlowKVM is published or could be listed, what each one needs and where it stands.
Text, images and answers for the forms are in [LISTING_KIT.md](LISTING_KIT.md). How the automated
channels work is in [DISTRIBUTION.md](DISTRIBUTION.md).

Status: ✅ live · ⏳ submitted, waiting · ⬜ to do · ⛔ not eligible or blocked

## Package managers and stores

| | Platform | Status | Next step | Who |
|---|---|---|---|---|
| ✅ | GitHub Releases + in-app updates | Live (0.3.1) | Nothing; CI releases every push to `main` | CI |
| ✅ | Website: https://fabwaseem.github.io/flowkvm/ | Live | Nothing | CI |
| ✅ | Scoop (bucket in this repo) | Live (0.3.1) | Nothing; CI updates it | CI |
| ✅ | SourceForge: https://sourceforge.net/projects/flowkvm/ | Live, syncs releases | Nothing | Automatic |
| ⏳ | winget (`AnjumLabs.FlowKVM`): [PR #492506](https://github.com/microsoft/winget-pkgs/pull/492506) | Validation checks 1–7 passed; install test running, then moderator review | Wait. For automatic later versions, add the `WINGET_TOKEN` secret (classic token, `public_repo` only) | You (token) |
| ⏳ | Chocolatey (`flowkvm`) | 0.3.1 pushed, in moderation (https://ch0.co/moderation) | Wait for the review emails; later versions are automatic | Automatic |
| ⏳ | Uptodown (Windows): https://www.uptodown.dev | 0.3.1 submitted, pending editor review (a few days) | New versions: upload them in the Developers Console (Files → Add new version) | You or on request |
| ⛔ | Microsoft Store | An EXE listing needs an Authenticode-signed installer | Either a paid certificate (below), or an MSIX package, which the Store signs itself (needs packaging work and testing of the input hooks under MSIX) | You (accounts) |
| ⬜ | UniGetUI and other winget/Scoop/Chocolatey front ends | Appears automatically once winget and Chocolatey approve | Nothing | Automatic |

## Code signing (unblocks the Store and removes SmartScreen warnings)

| | Platform | Status | Next step | Who |
|---|---|---|---|---|
| ⛔ | SignPath Foundation (free for open source): https://signpath.org | Decided against (2026-11-29) | None | Its certificate names SignPath Foundation as the publisher instead of Anjum Labs, every release needs manual approval, and it requires established reputation |
| ⬜ | Paid certificate in Anjum Labs' name (OV/EV, or Azure Trusted Signing where available) | Not started | Choose a provider; then add a signing step to `release.yml` | Shows Anjum Labs as publisher; yearly cost |

## Software directories and download sites

| | Platform | Status | Next step | Notes |
|---|---|---|---|---|
| ⏳ | AlternativeTo | In the free review queue, linked as an alternative to Mouse without Borders, Synergy, ShareMouse, Input Director, Deskflow, Multiplicity | After winget approves, add `AnjumLabs.FlowKVM` in the listing's winget field | Priority review is paid ($15) and optional |
| ⛔ | Softpedia | Not submitted | None | Softpedia doesn't accept apps with any AI-written code, and asks submitters to confirm that. FlowKVM was developed with AI assistance, so it doesn't qualify |
| ⬜ | MajorGeeks: https://www.majorgeeks.com/content/page/submit_software.html | To do | Check their current rules, then submit | Editorial pick, not guaranteed |
| ⬜ | FileHorse: https://www.filehorse.com/submit-software/ | To do | Check their current rules, then submit | |
| ⬜ | Neowin software news: https://www.neowin.net/news/submit | To do | Send a news tip with the next notable release | Works best for a launch or a big feature |
| ⬜ | SaaSHub: https://www.saashub.com/submit | To do | Submit; lists open-source desktop apps too | |
| ⬜ | OpenAlternative: https://openalternative.co/submit | To do | Submit as an open-source alternative to Synergy / ShareMouse | Free queue or paid expedite |
| ⬜ | LibHunt: https://www.libhunt.com | To do | Picks up GitHub projects; submit the repo | Developer-focused |
| ⬜ | Slant: https://www.slant.co | To do | Add FlowKVM as an option on "best software KVM" questions | Community-voted |

## Launch and community

| | Platform | Status | Next step | Notes |
|---|---|---|---|---|
| ⬜ | Product Hunt: https://www.producthunt.com/posts/new | To do | Plan a launch day; first comment is in the listing kit | One launch per product; prepare first |
| ⬜ | Hacker News "Show HN" | To do | Post `Show HN: FlowKVM – open-source software KVM for Windows (Rust)` with the GitHub link | Be around to answer comments |
| ⬜ | Reddit: r/software, r/windows, r/rust, r/opensource, r/homelab | To do | One post per subreddit, following each one's self-promotion rules | |
| ⬜ | Awesome lists: `Awesome-Windows/Awesome` (Utilities), `rust-unofficial/awesome-rust` (Applications) | To do | A pull request adding one line to each | awesome-rust asks for some stars/activity first |

## GitHub repository itself

| | Item | Status | Next step |
|---|---|---|---|
| ⬜ | Topics | None set | Add: `kvm`, `software-kvm`, `mouse-sharing`, `keyboard-sharing`, `clipboard`, `windows`, `rust`, `tauri` |
| ⬜ | Website link | Empty | Set to https://fabwaseem.github.io/flowkvm/ |
| ⬜ | Description | Old wording | "One keyboard and mouse for all your Windows PCs. Free, open-source software KVM." |
| ⬜ | Social preview image | None | Upload a 1280×640 image (for example the clipboard screenshot with the logo) in Settings → General |
