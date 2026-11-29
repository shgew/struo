package dev.struo.bazel;

import com.google.common.collect.ImmutableBiMap;
import com.google.common.collect.ImmutableList;
import com.google.common.collect.ImmutableMap;
import com.google.common.collect.ImmutableTable;
import com.google.devtools.build.lib.bazel.bzlmod.BazelDepGraphValue;
import com.google.devtools.build.lib.bazel.bzlmod.AttributeValues;
import com.google.devtools.build.lib.bazel.bzlmod.ExtensionIdentity;
import com.google.devtools.build.lib.bazel.bzlmod.GsonTypeAdapterUtil;
import com.google.devtools.build.lib.bazel.bzlmod.ModuleExtensionId;
import com.google.devtools.build.lib.bazel.bzlmod.ModuleExtensionUsage;
import com.google.devtools.build.lib.bazel.bzlmod.ModuleKey;
import com.google.devtools.build.lib.bazel.bzlmod.Tag;
import com.google.devtools.build.lib.cmdline.Label;
import com.google.devtools.build.lib.cmdline.RepositoryMapping;
import com.google.devtools.build.lib.cmdline.RepositoryName;
import com.google.devtools.build.lib.skyframe.RepositoryMappingValue;
import com.google.devtools.build.lib.vfs.PathFragment;
import com.google.gson.JsonArray;
import java.io.IOException;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.Map;
import net.starlark.java.syntax.Location;

record SelectedExtensions(
    ImmutableTable<ModuleExtensionId, ModuleKey, ModuleExtensionUsage> usages,
    ImmutableMap<ModuleExtensionId, String> names,
    ImmutableTable<ModuleExtensionId, String, RepositoryName> overrides,
    ImmutableMap<RepositoryName, ModuleExtensionId> generated,
    ImmutableMap<ModuleExtensionId, ImmutableMap<String, RepositoryName>> siblings) {

  static SelectedExtensions read(JsonArray records, Map<String, ModuleKey> keys,
      ImmutableMap<RepositoryName, ModuleKey> canonical) throws Exception {
    var usages = ImmutableTable.<ModuleExtensionId, ModuleKey, ModuleExtensionUsage>builder();
    var names = ImmutableMap.<ModuleExtensionId, String>builder();
    var overrides = ImmutableTable.<ModuleExtensionId, String, RepositoryName>builder();
    var generated = ImmutableMap.<RepositoryName, ModuleExtensionId>builder();
    var siblings = ImmutableMap.<ModuleExtensionId, ImmutableMap<String, RepositoryName>>builder();
    for (var value : records) {
      var record = value.getAsJsonObject();
      if (record.getAsJsonArray("usages").isEmpty()) throw new IOException("extension projection requires a usage owner");
      String label = SelectedGraph.string(record, "label");
      if (!label.startsWith("@@")) throw new IOException("extension label must be canonical");
      Label bzl = Label.parseCanonical(label);
      if (!canonical.containsKey(bzl.getRepository())) throw new IOException("extension owner must be a selected module");
      ModuleKey isolationOwner = null;
      String exported = null;
      if (record.has("isolation")) {
        var spec = record.getAsJsonObject("isolation");
        isolationOwner = keys.get(SelectedGraph.string(spec, "module_key"));
        if (isolationOwner == null) throw new IOException("unknown isolated extension owner");
        exported = SelectedGraph.string(spec, "exported_name");
        if (!exported.matches("[A-Za-z_][A-Za-z0-9_]*")) throw new IOException("invalid isolated extension exported name");
        if (record.getAsJsonArray("usages").size() != 1) {
          throw new IOException("isolated extension usage must belong to its isolation owner exactly once");
        }
      }
      var id = ExtensionIdentity.create(bzl, SelectedGraph.string(record, "name"), isolationOwner, exported);
      String unique = SelectedGraph.string(record, "unique_name");
      if (unique.isEmpty()) throw new IOException("extension unique name must not be empty");
      RepositoryName.create(unique);
      names.put(id, unique);
      var mapping = ImmutableMap.<String, RepositoryName>builder();
      for (var internal : record.getAsJsonArray("repositories")) {
        String name = internal.getAsString();
        RepositoryName.validateUserProvidedRepoName(name);
        var repo = RepositoryName.create(unique + "+" + name);
        if (canonical.containsKey(repo)) throw new IOException("extension repository collides with selected module");
        mapping.put(name, repo);
        generated.put(repo, id);
      }
      for (var entry : record.getAsJsonObject("overrides").entrySet()) {
        RepositoryName.validateUserProvidedRepoName(entry.getKey());
        var repo = RepositoryName.create(entry.getValue().getAsString());
        mapping.put(entry.getKey(), repo);
        overrides.put(id, entry.getKey(), repo);
      }
      var visible = mapping.buildKeepingLast();
      siblings.put(id, visible);
      var proxies = new LinkedHashMap<ModuleKey, ArrayList<ModuleExtensionUsage.Proxy>>();
      var declarationLabels = new LinkedHashMap<ModuleKey, String>();
      for (var item : record.getAsJsonArray("usages")) {
        var usage = item.getAsJsonObject();
        var key = keys.get(SelectedGraph.string(usage, "module_key"));
        if (key == null) throw new IOException("unknown extension usage owner");
        boolean dev = usage.has("dev_dependency") && usage.get("dev_dependency").getAsBoolean();
        if (dev && !key.equals(ModuleKey.ROOT)) throw new IOException("non-root dev extension usage must be pruned");
        if (isolationOwner != null && !isolationOwner.equals(key)) {
          throw new IOException("isolated extension usage must belong to its isolation owner");
        }
        String declaration = usage.has("declaration_label") ? SelectedGraph.string(usage, "declaration_label") : label;
        String previous = declarationLabels.putIfAbsent(key, declaration);
        if (previous != null && !previous.equals(declaration)) {
          throw new IOException("extension usage has conflicting declaration labels");
        }
        var imports = ImmutableBiMap.<String, String>builder();
        for (var entry : usage.getAsJsonObject("imports").entrySet()) {
          RepositoryName.validateUserProvidedRepoName(entry.getKey());
          String imported = entry.getValue().getAsString();
          if (!visible.containsKey(imported)) throw new IOException("extension imports undeclared repository " + imported);
          imports.put(entry.getKey(), imported);
        }
        var proxy = ModuleExtensionUsage.Proxy.builder()
            .setLocation(Location.BUILTIN).setContainingModuleFilePath(PathFragment.create("MODULE.bazel"))
            .setDevDependency(dev)
            .setImports(imports.buildOrThrow()).build();
        proxies.computeIfAbsent(key, unused -> new ArrayList<>()).add(proxy);
      }
      var tags = new LinkedHashMap<ModuleKey, ArrayList<Tag>>();
      if (record.has("tags")) {
        for (var item : record.getAsJsonArray("tags")) {
          var tag = item.getAsJsonObject();
          var key = keys.get(SelectedGraph.string(tag, "module_key"));
          if (key == null || !proxies.containsKey(key)) throw new IOException("unknown extension tag owner");
          boolean dev = tag.has("dev_dependency") && tag.get("dev_dependency").getAsBoolean();
          if (proxies.get(key).stream().noneMatch(proxy -> proxy.isDevDependency() == dev)) {
            throw new IOException("extension tag has no matching native usage flags");
          }
          var attributes = tag.has("values_json")
              ? GsonTypeAdapterUtil.LOCKFILE_GSON.fromJson(SelectedGraph.string(tag, "values_json"), AttributeValues.class)
              : GsonTypeAdapterUtil.LOCKFILE_GSON.fromJson(tag.get("values"), AttributeValues.class);
          tags.computeIfAbsent(key, unused -> new ArrayList<>()).add(Tag.builder()
              .setTagName(SelectedGraph.string(tag, "tag"))
              .setAttributeValues(attributes).setDevDependency(dev)
              .setLocation(Location.BUILTIN).build());
        }
      }
      for (var entry : proxies.entrySet()) {
        usages.put(id, entry.getKey(), ModuleExtensionUsage.builder().setExtensionBzlFile(declarationLabels.get(entry.getKey()))
            .setExtensionName(id.extensionName()).setIsolationKey(id.isolationKey())
            .setProxies(ImmutableList.copyOf(entry.getValue()))
            .setTags(ImmutableList.copyOf(tags.getOrDefault(entry.getKey(), new ArrayList<>())))
            .setRepoOverrides(ImmutableMap.of()).build());
      }
    }
    return new SelectedExtensions(usages.build(), names.buildOrThrow(), overrides.build(),
        generated.buildOrThrow(), siblings.buildOrThrow());
  }

  ImmutableMap<RepositoryName, RepositoryMappingValue> mappings(BazelDepGraphValue graph) {
    var result = ImmutableMap.<RepositoryName, RepositoryMappingValue>builder();
    for (var entry : generated.entrySet()) {
      var id = entry.getValue();
      var key = graph.getCanonicalRepoNameLookup().get(id.bzlFileLabel().getRepository());
      var entries = ImmutableMap.<String, RepositoryName>builder();
      entries.putAll(graph.getFullRepoMapping(key).entries());
      entries.putAll(siblings.get(id));
      result.put(entry.getKey(), RepositoryMappingValue.create(
          RepositoryMapping.create(entries.buildKeepingLast(), entry.getKey()), key.name(), key.version()));
    }
    return result.buildOrThrow();
  }
}
