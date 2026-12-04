// Carries a visit's campaign parameters (utm_*, ref) along links within
// struo.run, and makes every link to tuist.dev leave with a campaign: the
// visit's, or else a cross-site referral from the page the link is on. Tuist
// counts the landing and keeps the campaign at sign-up. Only the URL is used:
// nothing is stored on the visitor's device. Tuist's own copy lives in
// tuist/tuist at server/assets/shared/js/campaign-links.mjs.

const CAMPAIGN_PARAMS = ["utm_source", "utm_medium", "utm_campaign", "utm_content", "utm_term", "ref"]

// Partner links are tagged only on struo.run itself, so local, preview and
// self-built copies of the site send no referrals.
const SITE = "struo.run"
const PARTNER_HOSTS = ["tuist.dev", "www.tuist.dev"]

const hasCampaign = url => CAMPAIGN_PARAMS.some(name => url.searchParams.has(name))

/**
 * The URL to navigate to instead of `href` from `pageUrl`, or null to leave
 * the link alone. A link within the site gets the visit's campaign unless it
 * names one of its own. A tuist.dev link gets the visit's campaign over its
 * own tags; from a page without one, it keeps its own tags or is tagged as a
 * cross-site referral from that page. Other sites and jumps within the page
 * are left alone.
 */
export function carryCampaign(href, pageUrl) {
  const page = new URL(pageUrl)

  let target
  try {
    target = new URL(href, page)
  } catch {
    return null
  }

  const partner = PARTNER_HOSTS.includes(target.hostname) && page.hostname === SITE
  if (target.origin !== page.origin && !partner) return null
  // A visit sent here by tuist.dev (its cross-site tag) is not a campaign to
  // hand back to tuist.dev, which would credit itself.
  const returning = partner && page.searchParams.get("utm_source") === target.hostname.replace(/^www\./, "")
  const campaign = returning ? [] : CAMPAIGN_PARAMS.filter(name => page.searchParams.has(name))
  // A partner link's own tags only name its placement; the visit's campaign
  // is the first touch and replaces them.
  if (hasCampaign(target) && !(partner && campaign.length > 0)) return null
  if (target.origin === page.origin && target.pathname === page.pathname && target.search === "" && target.hash !== "") {
    return null
  }

  if (campaign.length > 0) {
    for (const name of CAMPAIGN_PARAMS) target.searchParams.delete(name)
    for (const name of campaign) target.searchParams.set(name, page.searchParams.get(name))
  } else if (partner) {
    target.searchParams.set("utm_source", SITE)
    target.searchParams.set("utm_medium", "referral")
    target.searchParams.set("utm_campaign", "cross-site")
    target.searchParams.set("utm_content", page.pathname)
  } else {
    return null
  }
  return target.toString()
}

export function initCampaignLinks(doc = document) {
  // Rewrite the link just before the browser follows it. `pointerdown` also
  // covers middle clicks and the context menu's "open in new tab".
  const rewrite = event => {
    const link = event.target instanceof Element ? event.target.closest("a[href]") : null
    if (!link) return
    const carried = carryCampaign(link.getAttribute("href"), doc.location.href)
    if (carried) link.setAttribute("href", carried)
  }

  doc.addEventListener("pointerdown", rewrite, true)
  doc.addEventListener("click", rewrite, true)
}
