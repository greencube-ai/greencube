// A page previewed as text has no folder to load its own files from, and the
// preview's policy allows only inline scripts and styles. Every site E2B and
// E4B built kept its code in script.js and its look in style.css (11 of 11 on
// 2026-10-21), so the preview showed a bare page whose buttons did nothing
// (a tester, twice). The page's own local files are put inline here, as the
// browser would have loaded them; links to the web are left as they are.

const LOCAL_SCRIPT = /<script\b([^>]*?)\s+src\s*=\s*["']([^"']+)["']([^>]*)>\s*<\/script\s*>/gi;
const LOCAL_STYLE = /<link\b[^>]*?\bhref\s*=\s*["']([^"']+\.css)(?:\?[^"']*)?["'][^>]*>/gi;

function isLocal(reference: string): boolean {
  return !/^[a-z][a-z0-9+.-]*:|^\/\//i.test(reference);
}

/** `reference` as written in `pageFile`, as a path inside the project. */
export function projectPath(pageFile: string, reference: string): string | null {
  const clean = reference.split(/[?#]/)[0];
  const base = clean.startsWith("/") ? [] : pageFile.replace(/\\/g, "/").split("/").slice(0, -1);
  for (const part of clean.replace(/\\/g, "/").split("/")) {
    if (part === "" || part === ".") continue;
    if (part === "..") {
      if (base.length === 0) return null;
      base.pop();
    } else {
      base.push(part);
    }
  }
  return base.length ? base.join("/") : null;
}

/** The local files a page loads: scripts and stylesheets, as project paths. */
export function localAssets(html: string, pageFile: string): string[] {
  const found = new Set<string>();
  for (const match of html.matchAll(LOCAL_SCRIPT)) {
    if (isLocal(match[2])) {
      const path = projectPath(pageFile, match[2]);
      if (path) found.add(path);
    }
  }
  for (const match of html.matchAll(LOCAL_STYLE)) {
    if (isLocal(match[1])) {
      const path = projectPath(pageFile, match[1]);
      if (path) found.add(path);
    }
  }
  return [...found];
}

/** The page with its local scripts and stylesheets written into it. A file
 *  that could not be read keeps its tag, as before. */
export function withLocalAssetsInline(html: string, pageFile: string, files: Record<string, string>): string {
  const read = (reference: string): string | undefined => {
    if (!isLocal(reference)) return undefined;
    const path = projectPath(pageFile, reference);
    return path ? files[path] : undefined;
  };
  return html
    .replace(LOCAL_SCRIPT, (tag, before: string, src: string, after: string) => {
      const code = read(src);
      // "</script" inside the code would end the inline script early.
      return code === undefined ? tag : `<script${before}${after}>${code.replace(/<\/script/gi, "<\\/script")}</script>`;
    })
    .replace(LOCAL_STYLE, (tag, href: string) => {
      const css = read(href);
      return css === undefined ? tag : `<style>${css.replace(/<\/style/gi, "<\\/style")}</style>`;
    });
}
