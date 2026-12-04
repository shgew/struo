import assert from "node:assert/strict"
import test from "node:test"

import {carryCampaign} from "./campaign_links.js"

const landing = "https://struo.run/docs?utm_source=hn&utm_campaign=launch"

test("carries the campaign to same-site links, keeping their own query", () => {
  assert.equal(carryCampaign("/blog?page=2", landing), "https://struo.run/blog?page=2&utm_source=hn&utm_campaign=launch")
})

test("does nothing within the site on a page without a campaign", () => {
  assert.equal(carryCampaign("/docs", "https://struo.run/"), null)
})

test("tags a tuist.dev link as a cross-site referral from the page", () => {
  assert.equal(
    carryCampaign("https://tuist.dev/users/register#top", "https://struo.run/docs/guide/infrastructure/tuist"),
    "https://tuist.dev/users/register?utm_source=struo.run&utm_medium=referral&utm_campaign=cross-site&utm_content=%2Fdocs%2Fguide%2Finfrastructure%2Ftuist#top",
  )
})

test("gives tuist.dev links the visit's campaign over their own tags", () => {
  assert.equal(
    carryCampaign("https://tuist.dev/?utm_source=struo.run&utm_campaign=cross-site&utm_content=footer", landing),
    "https://tuist.dev/?utm_source=hn&utm_campaign=launch",
  )
})

test("keeps a tuist.dev link's own tags on a page without a campaign", () => {
  assert.equal(carryCampaign("https://tuist.dev/?utm_campaign=cross-site", "https://struo.run/"), null)
})

test("leaves other sites alone, and tags tuist.dev links only on struo.run itself", () => {
  assert.equal(carryCampaign("https://github.com/tuist/struo", landing), null)
  assert.equal(carryCampaign("https://tuist.dev/", "http://localhost:4000/"), null)
})

test("does not hand tuist.dev's own cross-site tag back to it", () => {
  const fromTuist = "https://struo.run/docs?utm_source=tuist.dev&utm_medium=referral&utm_campaign=cross-site&utm_content=%2Fen%2Fdocs%2Fx"
  assert.equal(carryCampaign("https://tuist.dev/?utm_source=struo.run&utm_campaign=cross-site&utm_content=footer", fromTuist), null)
  assert.equal(
    carryCampaign("https://www.tuist.dev/users/register", fromTuist),
    "https://www.tuist.dev/users/register?utm_source=struo.run&utm_medium=referral&utm_campaign=cross-site&utm_content=%2Fdocs",
  )
  assert.equal(carryCampaign("/pricing", fromTuist), "https://struo.run/pricing?utm_source=tuist.dev&utm_medium=referral&utm_campaign=cross-site&utm_content=%2Fen%2Fdocs%2Fx")
})
