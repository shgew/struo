package com.google.devtools.build.lib.bazel.bzlmod;

import com.google.devtools.build.lib.cmdline.Label;
import java.util.Optional;

public final class ExtensionIdentity {
  public static ModuleExtensionId create(Label label, String name, ModuleKey owner, String exported) {
    return ModuleExtensionId.create(label, name, owner == null ? Optional.empty()
        : Optional.of(ModuleExtensionId.IsolationKey.create(owner, exported)));
  }
}
