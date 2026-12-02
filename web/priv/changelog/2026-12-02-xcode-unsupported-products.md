---
title: Diagnose unsupported Xcode products
date: 2026-12-02
---

Xcode graph loading now reports `xcode_product_type_unsupported` when a native
target has an unrecognized product type. The diagnostic names the target and
product type instead of silently returning an empty or incomplete graph.

Existing supported Xcode products and native Swift package metadata loading
are unchanged.
