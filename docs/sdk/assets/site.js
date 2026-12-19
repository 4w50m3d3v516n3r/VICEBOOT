// The C64 SDK's documentation site (ADR 0080): light or dark, the menu on small screens, copy
// buttons, the search, the table of contents that follows the reader, and the language switch
// that keeps the place on the page. No libraries; works from file://.
"use strict";

(function () {
  const body = document.body;
  const lang = body.dataset.lang || "en";
  const root = body.dataset.root || "";
  const words = {
    en: { copy: "Copy", copied: "Copied", none: "Nothing found." },
    de: { copy: "Kopieren", copied: "Kopiert", none: "Nichts gefunden." },
  }[lang];

  // Light or dark.
  const theme = document.querySelector(".theme");
  if (theme) {
    theme.addEventListener("click", () => {
      const next = document.documentElement.dataset.theme === "dark" ? "light" : "dark";
      document.documentElement.dataset.theme = next;
      try { localStorage.setItem("c64sdk-theme", next); } catch (e) { /* file:// may refuse */ }
    });
  }

  // The navigation on small screens.
  const menu = document.querySelector(".menu");
  if (menu) {
    menu.addEventListener("click", () => {
      const open = body.classList.toggle("nav-open");
      menu.setAttribute("aria-expanded", String(open));
    });
  }

  // The navigation opens at this page.
  const here = document.querySelector('nav.side a[aria-current="page"]');
  if (here) {
    for (let d = here.closest("details"); d; d = d.parentElement.closest("details")) d.open = true;
    // Only the navigation scrolls: scrollIntoView would move the page as well.
    const side = here.closest("nav.side");
    const a = here.getBoundingClientRect(), s = side.getBoundingClientRect();
    side.scrollTop += a.top - s.top - (side.clientHeight - a.height) / 2;
  }

  // Copy buttons on code (not on declarations).
  for (const pre of document.querySelectorAll("pre.code:not(.decl)")) {
    const b = document.createElement("button");
    b.className = "copy";
    b.type = "button";
    b.textContent = words.copy;
    b.addEventListener("click", async () => {
      const text = pre.querySelector("code").innerText;
      try {
        await navigator.clipboard.writeText(text);
      } catch (e) {
        const t = document.createElement("textarea");
        t.value = text;
        document.body.appendChild(t);
        t.select();
        document.execCommand("copy");
        t.remove();
      }
      b.textContent = words.copied;
      setTimeout(() => (b.textContent = words.copy), 1500);
    });
    pre.appendChild(b);
  }

  // The other language, at the same place.
  const other = document.querySelector("a.lang");
  if (other) other.addEventListener("click", () => { other.href = other.href.split("#")[0] + location.hash; });

  // The table of contents follows the reader.
  const tocLinks = Array.from(document.querySelectorAll("aside.toc a"));
  if (tocLinks.length && "IntersectionObserver" in window) {
    const byId = new Map(tocLinks.map((a) => [decodeURIComponent(a.hash.slice(1)), a]));
    const visible = new Set();
    const io = new IntersectionObserver((entries) => {
      for (const e of entries) (e.isIntersecting ? visible.add(e.target.id) : visible.delete(e.target.id));
      const first = tocLinks.find((a) => visible.has(decodeURIComponent(a.hash.slice(1))));
      if (first) { for (const a of tocLinks) a.classList.toggle("active", a === first); }
    }, { rootMargin: "-60px 0px -70% 0px" });
    for (const id of byId.keys()) { const el = document.getElementById(id); if (el) io.observe(el); }
  }

  // The search.
  const input = document.getElementById("search");
  const list = document.getElementById("results");
  if (!input || !list || !window.SEARCH) return;
  const texts = new Map((window.SEARCH_TEXT || []).map(([u, t]) => [u, t]));
  let selected = -1;

  function score(rec, terms) {
    const [title, url, kind, summary] = rec;
    const t = title.toLowerCase();
    const last = t.split("::").pop();
    const s = summary.toLowerCase();
    let total = 0;
    for (const q of terms) {
      let best = 0;
      if (last === q) best = 100;
      else if (last.startsWith(q)) best = 70;
      else if (t.includes(q)) best = 45;
      else if (s.includes(q)) best = 15;
      else {
        const page = texts.get(url.split("#")[0]);
        if (page && page.includes(q)) best = 5;
      }
      if (best === 0) return 0;
      total += best;
    }
    // Shorter names first among equals; whole pages a little before their parts.
    return total - t.length / 100 + (url.includes("#") ? 0 : 1);
  }

  function show() {
    const terms = input.value.toLowerCase().split(/\s+/).filter(Boolean);
    list.innerHTML = "";
    selected = -1;
    if (!terms.length) { list.hidden = true; return; }
    const found = window.SEARCH.map((r) => [score(r, terms), r]).filter(([s]) => s > 0).sort((a, b) => b[0] - a[0]).slice(0, 25);
    if (!found.length) {
      const li = document.createElement("li");
      li.className = "r-none";
      li.textContent = words.none;
      list.appendChild(li);
    }
    for (const [, [title, url, kind, summary]] of found) {
      const li = document.createElement("li");
      const a = document.createElement("a");
      a.href = root + url;
      const k = document.createElement("span"); k.className = "r-kind"; k.textContent = kind;
      const n = document.createElement("span"); n.className = "r-title"; n.textContent = title;
      const d = document.createElement("span"); d.className = "r-sum"; d.textContent = summary;
      a.append(k, n, d);
      li.appendChild(a);
      list.appendChild(li);
    }
    list.hidden = false;
  }

  function move(by) {
    const items = list.querySelectorAll("li a");
    if (!items.length) return;
    selected = (selected + by + items.length) % items.length;
    items.forEach((a, i) => a.parentElement.classList.toggle("sel", i === selected));
    items[selected].scrollIntoView({ block: "nearest" });
  }

  input.addEventListener("input", show);
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown") { e.preventDefault(); move(1); }
    else if (e.key === "ArrowUp") { e.preventDefault(); move(-1); }
    else if (e.key === "Enter") {
      const items = list.querySelectorAll("li a");
      const a = items[Math.max(selected, 0)];
      if (a) location.href = a.href;
    } else if (e.key === "Escape") { input.value = ""; show(); input.blur(); }
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "/" && document.activeElement !== input && !/input|textarea/i.test(document.activeElement.tagName)) {
      e.preventDefault();
      input.focus();
    }
  });
  document.addEventListener("click", (e) => { if (!e.target.closest(".search")) list.hidden = true; });
  input.addEventListener("focus", () => { if (input.value) show(); });
})();
