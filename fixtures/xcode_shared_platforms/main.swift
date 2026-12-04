import Shared

#if os(watchOS)
print(sharedWatchValue())
#else
print(sharedPhoneValue())
#endif
