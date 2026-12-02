#if WATCH_FRAMEWORK
public func sharedWatchValue() -> Int { 24 }
#else
public func sharedPhoneValue() -> Int { 42 }
#endif
