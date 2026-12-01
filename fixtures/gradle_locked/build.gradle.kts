plugins { `java-library` }
dependencyLocking { lockAllConfigurations() }
dependencies {
    implementation(libs.guava)
    implementation(libs.okio)
    testImplementation(libs.junit)
}
