#!/usr/bin/env python3
"""Script-free copy of fra_pool_report.html.

Renders the page in headless Chrome, then flattens it: every tab shown one after
another (the tab bar becomes links), the "Add to my pool" deck panels
pre-rendered as collapsible <details>, card images on hover by CSS, chart
tooltips as native <title> tooltips, and every <script> removed. Sorting and
filters need JavaScript and are gone (filters off, default sort); the set
scatter is drawn once per x axis.

    python3 scripts/fra_pool_report_static.py fra_pool_report.html fra_pool_report_static.html
"""
import os, re, subprocess, sys, tempfile

CHROME = os.path.expanduser("~/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome")

SNAPSHOT = r"""
<script>
(() => {
  const tabs = [...document.querySelectorAll("nav [role=tab]")];
  // every "Auction cards only"-style filter off, so tables and charts show everything
  for (const l of document.querySelectorAll("label.tog")) {
    const cb = l.querySelector("input");
    if (cb && cb.checked) { cb.checked = false; cb.onchange && cb.onchange(); }
  }
  for (const b of tabs) b.click();            // renders each tab's charts
  // "Add to my pool": one collapsible deck panel per played card
  if (typeof playedAdds !== "undefined" && typeof detail === "function") {
    const host = document.getElementById("adds-detail");
    const box = document.createElement("div");
    const h = document.createElement("h2"); h.textContent = "The deck each played card makes"; box.append(h);
    for (const r of playedAdds) {
      detail(r);
      const d = document.createElement("details"), s = document.createElement("summary");
      s.textContent = `${r.name}: played ${fmt(r.played.gain)} ± ${r.played.gain_ci.toFixed(1)}`;
      d.append(s, ...[...host.childNodes].map(n => n.cloneNode(true)));
      box.append(d);
    }
    host.replaceChildren(box);
  }
  // tabs -> one long page
  const nav = document.querySelector("nav");
  for (const b of tabs) {
    const sec = document.getElementById("tab-" + b.dataset.tab);
    if (!sec) continue;
    sec.classList.remove("hidden"); sec.hidden = false;
    const h = document.createElement("h1"); h.className = "static-tab"; h.textContent = b.textContent; sec.prepend(h);
    const a = document.createElement("a"); a.href = "#tab-" + b.dataset.tab; a.textContent = b.textContent; a.className = b.className;
    b.replaceWith(a);
  }
  // set ranking scatter: one chart per x axis instead of the axis toggle
  const sc = document.getElementById("scatter");
  if (sc && typeof scatter === "function") {
    const parts = [];
    for (const k of ["gain", "draftsim", "gih", "sim"]) {
      scatterX = k; scatterY = "pg"; scatter();
      const d = document.createElement("div"), h = document.createElement("h3"), p = document.createElement("p");
      h.textContent = "Played rating vs " + scatterAxes[k].split(" (")[0];
      p.className = "sub"; p.textContent = document.getElementById("scatter-sub").textContent;
      d.append(h, p, ...[...sc.childNodes].map(n => n.cloneNode(true)));
      parts.push(d);
    }
    sc.replaceChildren(...parts);
    document.getElementById("scatter-sub")?.remove();
    const t = document.getElementById("scatter-title"); if (t) t.textContent = "Played rating vs the other ratings";
  }
  // controls that need JavaScript
  for (const e of document.querySelectorAll(".filters, #auction-note")) e.remove();
  for (const e of document.querySelectorAll("p.sub")) e.textContent = e.textContent.replace(" Click a row to see the deck it makes.", " The deck each played card makes is listed below the table.");
  if (typeof linkCards === "function") linkCards();
  // auction tab's deck tabs -> all panels, titled
  for (const t of document.querySelectorAll("#tab-auction .tabs")) {
    for (const b of t.querySelectorAll("button[data-deck]")) {
      const p = document.getElementById("deck-" + b.dataset.deck);
      if (!p) continue;
      p.hidden = false;
      const h = document.createElement("h3"); h.textContent = b.textContent.replace(/(\d)%/, "$1% "); p.prepend(h);
    }
    t.remove();
  }
  document.getElementById("theme")?.remove();
  for (const id of ["tip", "atip"]) document.getElementById(id)?.remove();
  // tooltips: data-tip -> <title> (SVG) / title attribute (HTML)
  const SVGNS = "http://www.w3.org/2000/svg";
  for (const e of document.querySelectorAll("[data-tip]")) {
    if (e instanceof SVGElement) { const t = document.createElementNS(SVGNS, "title"); t.textContent = e.dataset.tip; e.prepend(t); }
    else e.title = e.dataset.tip;
  }
  // card images on hover, CSS only
  for (const e of document.querySelectorAll("[data-card]")) {
    const name = e.dataset.card, c = byName[name];
    if (e instanceof SVGElement) { const t = document.createElementNS(SVGNS, "title"); t.textContent = name; e.prepend(t); continue; }
    if (!c || !c.img) continue;
    const img = document.createElement("img");
    img.className = "cimg"; img.loading = "lazy"; img.alt = ""; img.src = c.img;
    const at = e.tagName === "TR" ? (e.querySelector("td.name") || e.cells[0]) : e;
    if (at.querySelector(":scope > img.cimg")) continue;
    at.classList.add("chost"); at.append(img);
  }
  const st = document.createElement("style");
  st.textContent = `
    .chost { position: relative; }
    img.cimg { display: none; position: absolute; left: 0; top: 100%; width: 230px; z-index: 60;
      border-radius: 11px; box-shadow: 0 6px 22px rgba(0,0,0,.35); pointer-events: none; }
    .chost:hover > img.cimg, tr:hover > td.chost > img.cimg { display: block; }
    h1.static-tab { margin: 40px 0 12px; padding-top: 16px; border-top: 2px solid var(--border, #ccc); }
    details { margin: 6px 0; } summary { cursor: pointer; font-weight: 600; }
    th { cursor: default !important; }`;
  document.head.append(st);
  document.documentElement.setAttribute("data-static", "1");
})();
</script>
"""


def main():
    src, out = sys.argv[1], sys.argv[2]
    html = open(src).read()
    i = html.rindex("</body>")
    with tempfile.NamedTemporaryFile("w", suffix=".html", delete=False) as f:
        f.write(html[:i] + SNAPSHOT + html[i:])
        tmp = f.name
    try:
        dom = subprocess.run([CHROME, "--headless", "--no-sandbox", "--disable-gpu", "--window-size=1400,1000",
                              "--virtual-time-budget=10000", "--dump-dom", "file://" + tmp],
                             capture_output=True, text=True, check=True).stdout
    finally:
        os.unlink(tmp)
    if 'data-static="1"' not in dom:
        sys.exit("snapshot script did not run")
    dom = re.sub(r"<script\b[^>]*>.*?</script>", "", dom, flags=re.S | re.I)
    dom = re.sub(r'\s(on[a-z]+)="[^"]*"', "", dom)
    dom = dom.replace(' data-static="1"', "")
    if not dom.lstrip().lower().startswith("<!doctype"):
        dom = "<!doctype html>\n" + dom
    open(out, "w").write(dom)
    print(f"wrote {out}: {len(dom):,} bytes, {dom.lower().count('<script')} scripts")


if __name__ == "__main__":
    main()
