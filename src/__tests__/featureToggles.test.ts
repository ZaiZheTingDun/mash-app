import { describe, expect, it } from "vitest";
import { createFeatureToggles as createTogglesForVersion } from "../featureToggles";

function createFeatureToggles(env: Parameters<typeof createTogglesForVersion>[0], version = "0.33.0") {
  return createTogglesForVersion(env, version);
}

describe("feature toggles", () => {
  it("allows tilted star orbits to be disabled without changing other features", () => {
    expect(createFeatureToggles({
      DEV: false,
      VITE_FEATURE_TILTED_STAR_ORBITS_BACKGROUND: "false",
    })).toEqual({ ...createFeatureToggles({ DEV: false }), tiltedStarOrbitsBackground: false });
  });

  it("enables unfinished tools by default during development", () => {
    expect(createFeatureToggles({ DEV: true })).toEqual({
      servantEnhancement: true,
      craftEssenceEnhancement: true,
      friendPointSummon: true,
      rankUpQuest: true,
      cvDebug: true,
      grandCardPriority: true,
      turnAttackModes: true,
      settingsDebug: true,
      tiltedStarOrbitsBackground: true,
    });
  });

  it("keeps released tools available in production builds", () => {
    expect(createFeatureToggles({ DEV: false })).toEqual({
      servantEnhancement: false,
      craftEssenceEnhancement: true,
      friendPointSummon: true,
      rankUpQuest: true,
      cvDebug: false,
      grandCardPriority: false,
      turnAttackModes: true,
      settingsDebug: false,
      tiltedStarOrbitsBackground: true,
    });
  });

  it("enables CV debug and application debug settings for a Beta release", () => {
    expect(createFeatureToggles({ DEV: false }, "0.33.0-beta.148")).toEqual({
      ...createFeatureToggles({ DEV: false }),
      cvDebug: true,
      settingsDebug: true,
    });
  });

  it("honors an explicit CV debug opt-out in a Beta release", () => {
    expect(createFeatureToggles({
      DEV: false,
      VITE_FEATURE_CV_DEBUG: "false",
    }, "0.33.0-beta.148")).toMatchObject({ cvDebug: false, settingsDebug: true });
  });

  it.each(["0.33.0-rc.1", "0.33.0-beta.0", "0.33.0-beta.1.preview"])(
    "keeps CV debug and application debug settings hidden in a release with version %s",
    (version) => {
      expect(createFeatureToggles({ DEV: false }, version)).toMatchObject({
        cvDebug: false,
        settingsDebug: false,
      });
    },
  );

  it("allows production builds to opt in per feature", () => {
    expect(
      createFeatureToggles({
        DEV: false,
        VITE_FEATURE_SERVANT_ENHANCEMENT: "true",
        VITE_FEATURE_CRAFT_ESSENCE_ENHANCEMENT: "yes",
        VITE_FEATURE_FRIEND_POINT_SUMMON: "enabled",
        VITE_FEATURE_RANK_UP_QUEST: "true",
        VITE_FEATURE_CV_DEBUG: "1",
        VITE_FEATURE_GRAND_CARD_PRIORITY: "on",
        VITE_FEATURE_TURN_ATTACK_MODES: "true",
      })
    ).toEqual({
      servantEnhancement: true,
      craftEssenceEnhancement: true,
      friendPointSummon: true,
      rankUpQuest: true,
      cvDebug: true,
      grandCardPriority: true,
      turnAttackModes: true,
      settingsDebug: false,
      tiltedStarOrbitsBackground: true,
    });
  });

  it("keeps craft essence enhancement independent from servant enhancement", () => {
    expect(
      createFeatureToggles({
        DEV: false,
        VITE_FEATURE_SERVANT_ENHANCEMENT: "false",
        VITE_FEATURE_CRAFT_ESSENCE_ENHANCEMENT: "true",
      })
    ).toMatchObject({
      servantEnhancement: false,
      craftEssenceEnhancement: true,
    });
  });

  it("allows explicit production opt-outs for summon and rank-up quests", () => {
    expect(createFeatureToggles({
      DEV: false,
      VITE_FEATURE_FRIEND_POINT_SUMMON: "false",
      VITE_FEATURE_RANK_UP_QUEST: "false",
    })).toMatchObject({ friendPointSummon: false, rankUpQuest: false });
  });

  it("allows released attack modes to be disabled explicitly", () => {
    expect(
      createFeatureToggles({
        DEV: false,
        VITE_FEATURE_TURN_ATTACK_MODES: "false",
      })
    ).toMatchObject({
      turnAttackModes: false,
    });
  });
});
