/// A picture in a reply that lives on the web: shown as a link, not loaded.
/// Loaded inline it was fetched from the internet even with Online off, and
/// an address an engine remembered wrongly showed as a broken picture.
export function isWebImage(src: unknown): boolean {
  return typeof src === "string" && /^\s*(https?:)?\/\//i.test(src);
}
