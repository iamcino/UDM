"use strict";
/*
 * Universal Download Manager - capture rule prefilter (0.7.0, design D5.3).
 *
 * A line-for-line mirror of crates/core/src/capture_rules.rs `decide`.
 * The extension uses it only to skip an offer UDM would obviously leave;
 * UDM re-decides every offer. Both implementations run the shared vectors
 * in crates/core/tests/data/capture_rules_vectors.json (A15), so they
 * cannot drift silently.
 *
 * Environment-free (no browser APIs): loads under Node for the tests and
 * via importScripts / background scripts in the browser.
 */

function norm(s) {
  return String(s == null ? "" : s).trim().toLowerCase();
}

// scheme://authority/path?query#fragment, without the URL parser (its
// normalisation differs from the Rust side): scheme and host lower-case,
// host without userinfo/port, path without query/fragment.
function splitUrl(url) {
  const i = url.indexOf("://");
  if (i < 0) return null;
  const scheme = url.slice(0, i).toLowerCase();
  const rest = url.slice(i + 3);
  let end = rest.search(/[/?#]/);
  if (end < 0) end = rest.length;
  let authority = rest.slice(0, end);
  const tail = rest.slice(end);
  const at = authority.lastIndexOf("@");
  if (at >= 0) authority = authority.slice(at + 1);
  let host;
  if (authority.startsWith("[")) {
    host = authority.slice(1).split("]")[0];
  } else {
    host = authority.split(":")[0];
  }
  let pathEnd = tail.search(/[?#]/);
  if (pathEnd < 0) pathEnd = tail.length;
  return { scheme, host: host.toLowerCase(), path: tail.slice(0, pathEnd) };
}

function hostMatches(host, rawRule) {
  const rule = norm(rawRule);
  if (!rule) return false;
  if (rule.startsWith("*.")) {
    const base = rule.slice(2);
    return host === base || host.endsWith("." + base);
  }
  return host === rule;
}

function suffixOf(name) {
  const parts = name.split(/[/\\]/);
  const base = parts[parts.length - 1];
  const dot = base.lastIndexOf(".");
  if (dot < 0) return null;
  const ext = base.slice(dot + 1);
  return ext ? ext.toLowerCase() : null;
}

function mimeMatches(contentType, rawRule) {
  const mime = norm(String(contentType).split(";")[0]);
  const rule = norm(rawRule);
  if (!mime || !rule) return false;
  if (rule.endsWith("/*")) return mime.split("/")[0] === rule.slice(0, -2);
  return mime === rule;
}

function listHasSuffix(list, suffix) {
  return (list || []).some((t) => norm(t).replace(/^\.+/, "") === suffix);
}

function nonEmpty(s) {
  return typeof s === "string" && s.trim() !== "" ? s : null;
}

/** Decide one offer view against a D5.3 rules snapshot. */
function decide(offer, rules) {
  const leave = (reason) => ({ take: false, rule: reason, reason });
  const take = (reason) => ({ take: true, rule: reason, reason });
  if (!rules.enabled) return leave("off");
  const parts = splitUrl(String(offer.url || "").trim());
  if (!parts) return leave("scheme");
  if (parts.scheme !== "http" && parts.scheme !== "https") return leave("scheme");
  const host = parts.host;
  if ((rules.exclude_hosts || []).some((r) => hostMatches(host, r))) return leave("excluded-host");
  const urlLower = String(offer.url || "").toLowerCase();
  if ((rules.exclude_urls || []).map(norm).some((r) => r && urlLower.includes(r))) {
    return leave("excluded-url");
  }
  const filename = nonEmpty(offer.filename) || nonEmpty(offer.disposition_filename) || parts.path;
  const suffix = suffixOf(filename);
  const nameLower = filename.toLowerCase();
  if (
    (rules.exclude_types || []).map(norm).some((t) => {
      const s = t.replace(/^\.+/, "");
      return s && nameLower.endsWith("." + s);
    })
  ) {
    return leave("excluded-type");
  }
  const include = rules.include_hosts || [];
  if (include.length > 0 && !include.some((r) => hostMatches(host, r))) return leave("not-included");
  const method = String(offer.method || "").trim().toUpperCase();
  if (!method) return leave("method-unknown");
  if (offer.body_truncated || (method !== "GET" && !(method === "POST" && offer.body_replayable))) {
    return leave("not-replayable");
  }
  // The user pressed the download button for this media, so what it is
  // and how big its playlist is no longer matter.
  if (offer.trigger === "media") return take("media");
  if (typeof offer.content_length === "number" && rules.min_size > 0 && offer.content_length < rules.min_size) {
    return leave("too-small");
  }
  const attachment = !!nonEmpty(offer.disposition_filename);
  const typed = suffix !== null && listHasSuffix(rules.types, suffix);
  const mimed = !!offer.content_type && (rules.mimes || []).some((r) => mimeMatches(offer.content_type, r));
  if (attachment || typed || mimed) return take("type");
  if (offer.trigger === "download" && rules.all_browser_downloads) return take("browser-download");
  return leave("not-a-download");
}

const captureRulesApi = { decide, hostMatches, splitUrl };
if (typeof module !== "undefined" && module.exports) module.exports = captureRulesApi;
if (typeof globalThis !== "undefined") globalThis.UdmCaptureRules = captureRulesApi;
