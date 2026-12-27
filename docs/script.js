(async function loadLatestRelease() {
  const repo = "aCertainYoyo/Simple-Launcher";
  const apiUrl = `https://api.github.com/repos/${repo}/releases/latest`;

  try {
    const res = await fetch(apiUrl, {
      headers: { Accept: "application/vnd.github+json" },
    });
    if (!res.ok) return;

    const release = await res.json();
    const tag = release.tag_name || "v1.1.0";
    const versionEl = document.getElementById("latest-version");
    if (versionEl) versionEl.textContent = tag;

    const assets = Array.isArray(release.assets) ? release.assets : [];
    const setupAsset = assets.find((a) => /setup|installer/i.test(a.name) && a.name.endsWith(".exe"));
    const portableAsset = assets.find((a) => !/setup|installer/i.test(a.name) && a.name.endsWith(".exe"));

    const setupBtn = document.getElementById("download-setup");
    if (setupBtn && setupAsset) {
      setupBtn.href = setupAsset.browser_download_url;
      setupBtn.textContent = `Download Installer (${tag})`;
    }

    const portableBtn = document.getElementById("download-portable");
    if (portableBtn && portableAsset) {
      portableBtn.href = portableAsset.browser_download_url;
      portableBtn.textContent = `Portable .exe`;
    }

    const titleEl = document.getElementById("release-title");
    if (titleEl) {
      titleEl.textContent = release.name ? `${release.name} (${tag})` : `Release ${tag}`;
    }

    const notesEl = document.getElementById("release-notes");
    if (notesEl && release.body && release.body.trim().length > 0) {
      notesEl.textContent = release.body.trim();
    }
  } catch (_) {
    // Fallback links already point to GitHub Releases
  }
})();
