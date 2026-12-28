# Submit Rustube to F-Droid

The proposed application ID is `io.github.faisaljs.rustube`. The first stable version is 1.0.0, Android version code 8. The recipe builds the unsigned universal APK from source, using the public version tag. It excludes the GitHub update feature. The F-Droid client handles updates. The listing discloses the dependency on YouTube with the NonFreeNet anti-feature.

## Before opening the merge request

1. Check the [inclusion policy](https://f-droid.org/docs/Inclusion_Policy/). F-Droid generally expects six months of active public development. Its exceptions include demonstrated users, authors already maintaining another F-Droid app and event-specific apps. The earliest commit in this checkout is dated 26 December 2026. If public development began then, the six-month point is 26 June 2027. Provide genuine evidence if requesting earlier review.
2. Publish the reviewed source, including the [listing](../fastlane/metadata/android/en-US), [license](../LICENSE) and build scripts. Push the matching `v1.0.0` tag after configuring the [release key](../RELEASING.md). If submitting a later version, update the recipe, version code, changelog and tag together.
3. Follow the [F-Droid quick start](https://f-droid.org/docs/Submitting_to_F-Droid_Quick_Start_Guide/). Fork [fdroiddata](https://gitlab.com/fdroid/fdroiddata) on GitLab and create a branch. Copy only [the recipe](metadata/io.github.faisaljs.rustube.yml) into that checkout's `metadata/` directory. Screenshots and descriptions come from Rustube's tagged source.
4. From the fdroiddata checkout with fdroidserver installed, run the following commands. The build needs the public tag.

```sh
fdroid lint io.github.faisaljs.rustube
fdroid rewritemeta --list io.github.faisaljs.rustube
fdroid build --verbose io.github.faisaljs.rustube:8
```

5. Commit the recipe and open a merge request against fdroiddata. Include the source tag, build notes and any eligibility evidence. F-Droid builds and signs the APK after review. Never attach your private key.

## Local build

With the [Android prerequisites](../README.md) installed, run these commands from the Rustube source root.

```sh
bash native/build.sh all fdroid
python3 native/verify.py fdroid
```

The unsigned output is `native/target/fdroid/Rustube-universal.apk`. It is for verification, not installation. F-Droid's independent build environment may require adjustments to the recipe.
