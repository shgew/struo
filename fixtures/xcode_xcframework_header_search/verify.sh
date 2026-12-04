#!/bin/bash
set -euo pipefail

work=$1
mode=$2
case "$mode" in
    xcode) product="$work/products/Debug/Consumer.framework/Consumer" ;;
    struo) product="$work/project/.struo/out/Consumer/Consumer.framework/Consumer" ;;
    *) exit 2 ;;
esac
"$work/check" "$product" "${3:-consumer_value}"
