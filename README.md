# The railplan page

Static site, no build step: edit the files directly. `index.html` is English, `fr/index.html` is French; keep both in step.
`assets/site.css` and `assets/site.js` serve both pages.

## At each release

In **both** pages:

1. In `#download`, between the comments "TO UPDATE AT EACH RELEASE" and "END OF THE PART TO UPDATE": the three addresses,
   the three sizes and the version line. The main buttons take their address from there.
2. `softwareVersion` in the search engine data, at the end of `<head>`.
3. The version in the note of `#pieces` and in the last answer of `#questions`. Search for the old number to find them all.
4. If the catalogue changed: the figures of `#pieces`. `railplan-cli check assets/params` gives the total.

Then click the three downloads, and check that the pictures still look like the program.

## If the address changes

Internal paths are relative. Change the full address in the `canonical`, `hreflang` and `og:` lines and the search
engine data of both pages, in `sitemap.xml`, and the paths in `404.html`.

## Font

Barlow Condensed SemiBold, reduced to Latin characters, under the SIL Open Font License (`assets/font/OFL.txt`).
