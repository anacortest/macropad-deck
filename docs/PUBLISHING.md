# Publishing Macro Deck and the GNOME Files profile

## First push

Use the clean `macro-deck` repository and the separate `macro-deck-nautilus` repository. These commands assume the two directories are siblings. Keep any private development history and local backup bundles outside them.

1. Review the files, author address and history in each repository. Confirm that the GPL-3.0-or-later license and packaging changes are committed in both repositories. The sample profile's CC0 notice applies only to that example.
2. On GitHub, [create two empty repositories](https://docs.github.com/en/migrations/importing-source-code/using-the-command-line-to-import-source-code/adding-locally-hosted-code-to-github) named `macropad-deck` and `macro-deck-nautilus`. Leave GitHub's README, .gitignore and license initialization unchecked. Start private if you want to review the hosted files before making them public.
3. In each local directory, run the checks below. Confirm the branch, source files, commits and any existing remotes. Inspect the output for credentials, machine paths, personal data and build products.

```sh
git status --short --branch
git remote -v
git log --all --format='%h %an <%ae> %s'
git ls-files
```

4. From the parent directory, set the owner to your GitHub login or organization. Use an authenticated Git client. These examples use HTTPS. If you have configured SSH, copy each SSH URL from GitHub instead.

```sh
owner=YOUR_GITHUB_OWNER
git -C macro-deck remote add origin "https://github.com/$owner/macropad-deck.git"
git -C macro-deck push -u origin main
git -C macro-deck-nautilus remote add origin "https://github.com/$owner/macro-deck-nautilus.git"
git -C macro-deck-nautilus push -u origin main
```

If an origin already exists, verify its URL before pushing. If GitHub reports unrelated history, check the destination instead of forcing the push. Review both repositories in the browser. Continue development in the published checkouts to keep the histories separate.

## Release assets

From the main repository follow the [build matrix](../Development.md#release-builds). Run `python3 tests/release.py` to check the assembled set. For the main project select the existing annotated tag, paste [the release notes](../packaging/RELEASE.md), mark the beta as a prerelease and attach all eight files in `target/releases/v<version>/`. The binaries stay out of source control. The separate extension ZIP is for manual installation.

## Profile release

From the same parent directory, follow [Development](../Development.md) to test and package the main project. Build the profile against the release binaries.

```sh
cd macro-deck
bash packaging/build.sh
export PATH="$PWD/target/release:$PATH"
cd ../macro-deck-nautilus
python3 test.py ../macro-deck/config/example.json
sha256sum nautilus.macrodeck > nautilus.macrodeck.sha256
```

In the profile repository choose **Releases → Draft a new release**. Create a tag for the tested commit, describe requirements and limitations and mark previews as prereleases. Upload `nautilus.macrodeck` and its checksum to the profile release. The automatically generated source ZIP is different from the installable profile. Check downloads from a clean account. See [GitHub release instructions](https://docs.github.com/en/repositories/releasing-projects-on-github/managing-releases-in-a-repository).

## Sponsor buttons

**One link for both platforms.** Create a project page on [Ko-fi](https://ko-fi.com/), configure payments and check the page as a visitor. Use its public handle in the examples below. Choose a project handle if you want to keep personal account names out of the sources. The handle will be visible wherever you publish it.

**GitHub.** In each repository open **Settings → General → Features → Sponsorships → Set up sponsor button**. Create or edit `.github/FUNDING.yml` on the default branch. For Ko-fi alone, use

```yaml
ko_fi: YOUR_PUBLIC_HANDLE
```

For native [GitHub Sponsors](https://docs.github.com/en/sponsors/receiving-sponsorships-through-github-sponsors/setting-up-github-sponsors-for-your-personal-account), check eligibility, enable two-factor authentication, complete the profile, tiers and payout onboarding, and wait for approval. Add `github: YOUR_SPONSORED_LOGIN` once the page is live. Keep only active options. Confirm **Sponsor** opens the correct destination. See [GitHub funding settings](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/displaying-a-sponsor-button-in-your-repository).

**GNOME Extensions.** For a future listing, merge the following fields into `frontends/gnome/metadata.json` with real values. The Ko-fi key here is `kofi`. GitHub Sponsors uses `github`. Omit the donations object until a page is live.

```json
{
  "url": "https://github.com/OWNER/macropad-deck",
  "donations": { "kofi": "YOUR_PUBLIC_HANDLE" }
}
```

This metadata is for the extension listing. It does not add a button to the dock. Before submitting to [GNOME Extensions](https://extensions.gnome.org/upload/), include the GPL license, provide the public project URL and review the extension archive. The current per-user package includes Python editor scripts and depends on a separate daemon. GNOME restricts external scripts and forbids bundled binary executables. Plan a separate extension-only distribution, keeping the editor and daemon independently installed, and test the resulting integration. Check [metadata fields](https://gjs.guide/extensions/overview/anatomy.html#donations) and the [review guidelines](https://gjs.guide/extensions/review-guidelines/review-guidelines.html) before submitting.
