(function initDownloads() {
  const repo = "aCertainYoyo/Simple-Launcher";
  const releasesFallback = `https://github.com/${repo}/releases/latest`;
  const apiUrl = `https://api.github.com/repos/${repo}/releases/latest`;

  const PLATFORMS = {
    "win-x64": {
      label: "Download for Windows (x64)",
      match: (name) =>
        /setup|installer/i.test(name) &&
        !/arm64/i.test(name) &&
        name.toLowerCase().endsWith(".exe"),
    },
    "win-arm64": {
      label: "Download for Windows (ARM64)",
      match: (name) =>
        /setup|installer/i.test(name) &&
        /arm64/i.test(name) &&
        name.toLowerCase().endsWith(".exe"),
    },
    "macos-arm64": {
      label: "Download for macOS (Apple Silicon)",
      match: (name) => name.toLowerCase().endsWith(".dmg"),
    },
    "linux-appimage": {
      label: "Download for Linux (AppImage)",
      match: (name) => name.toLowerCase().endsWith(".appimage"),
    },
    "linux-deb": {
      label: "Download for Linux (.deb)",
      match: (name) => name.toLowerCase().endsWith(".deb"),
    },
    "linux-rpm": {
      label: "Download for Linux (.rpm)",
      match: (name) => name.toLowerCase().endsWith(".rpm"),
    },
  };

  function detectPlatform() {
    const ua = (navigator.userAgent || "").toLowerCase();
    const plat = (
      (navigator.userAgentData && navigator.userAgentData.platform) ||
      navigator.platform ||
      ""
    ).toLowerCase();

    if (plat.includes("mac") || ua.includes("mac os")) {
      return "macos-arm64";
    }
    if (plat.includes("linux") || (ua.includes("linux") && !ua.includes("android"))) {
      return "linux-appimage";
    }
    if (ua.includes("arm64") || ua.includes("aarch64") || ua.includes("woa")) {
      return "win-arm64";
    }
    return "win-x64";
  }

  const dropdown = document.getElementById("download-dropdown");
  const toggleBtn = document.getElementById("download-toggle");
  const primaryLink = document.getElementById("download-primary");
  const primaryLabel = document.getElementById("download-primary-label");
  const menuItems = Array.from(document.querySelectorAll(".download-item"));

  const urlsByPlatform = {};
  let detected = detectPlatform();

  function applyPrimarySelection(key) {
    detected = key;
    const cfg = PLATFORMS[key] || PLATFORMS["win-x64"];
    if (primaryLabel) primaryLabel.textContent = cfg.label;
    if (primaryLink) primaryLink.href = urlsByPlatform[key] || releasesFallback;
    menuItems.forEach((el) => {
      el.classList.toggle("active", el.dataset.platform === key);
    });
  }

  // Refine ARM64 detection on Chromium via High-Entropy Client Hints when available
  if (
    navigator.userAgentData &&
    typeof navigator.userAgentData.getHighEntropyValues === "function"
  ) {
    navigator.userAgentData
      .getHighEntropyValues(["architecture", "platform"])
      .then((hints) => {
        const p = (hints.platform || "").toLowerCase();
        const a = (hints.architecture || "").toLowerCase();
        if (p.includes("windows") && a.includes("arm")) {
          applyPrimarySelection("win-arm64");
        }
      })
      .catch(() => {});
  }

  applyPrimarySelection(detected);

  if (toggleBtn && dropdown) {
    toggleBtn.addEventListener("click", (e) => {
      e.preventDefault();
      e.stopPropagation();
      const open = dropdown.classList.toggle("open");
      toggleBtn.setAttribute("aria-expanded", open ? "true" : "false");
    });

    document.addEventListener("click", (e) => {
      if (!dropdown.contains(e.target)) {
        dropdown.classList.remove("open");
        toggleBtn.setAttribute("aria-expanded", "false");
      }
    });

    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        dropdown.classList.remove("open");
        toggleBtn.setAttribute("aria-expanded", "false");
      }
    });
  }

  menuItems.forEach((el) => {
    el.addEventListener("click", () => {
      const key = el.dataset.platform;
      if (key && PLATFORMS[key]) {
        applyPrimarySelection(key);
      }
      if (dropdown && toggleBtn) {
        dropdown.classList.remove("open");
        toggleBtn.setAttribute("aria-expanded", "false");
      }
    });
  });

  // Load latest GitHub Release assets dynamically
  (async function loadLatestRelease() {
    try {
      const res = await fetch(apiUrl, {
        headers: { Accept: "application/vnd.github+json" },
      });
      if (!res.ok) return;

      const release = await res.json();
      const tag = release.tag_name || "v1.2.10";
      const versionEl = document.getElementById("latest-version");
      if (versionEl) versionEl.textContent = tag;

      const assets = Array.isArray(release.assets) ? release.assets : [];

      Object.keys(PLATFORMS).forEach((key) => {
        const asset = assets.find((a) => PLATFORMS[key].match(a.name));
        if (asset) {
          urlsByPlatform[key] = asset.browser_download_url;
        }
      });

      menuItems.forEach((el) => {
        const key = el.dataset.platform;
        if (urlsByPlatform[key]) {
          el.href = urlsByPlatform[key];
        }
      });

      applyPrimarySelection(detected);

      const portableAsset = assets.find((a) => {
        const l = a.name.toLowerCase();
        return (
          l.endsWith(".exe") &&
          !l.includes("setup") &&
          !l.includes("installer") &&
          !l.includes("arm64")
        );
      });
      const portableBtn = document.getElementById("download-portable");
      if (portableBtn && portableAsset) {
        portableBtn.href = portableAsset.browser_download_url;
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
})();
