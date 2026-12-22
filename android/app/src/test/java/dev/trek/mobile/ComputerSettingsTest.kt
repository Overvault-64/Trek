package dev.trek.mobile

import dev.trek.mobile.demo.DemoSettings
import dev.trek.mobile.model.ModelNaming
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.Access
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ComputerSettings
import dev.trek.mobile.proto.DoRuleAction
import dev.trek.mobile.proto.GetRules
import dev.trek.mobile.proto.ProjectSwitch
import dev.trek.mobile.proto.Rule
import dev.trek.mobile.proto.RuleKind
import dev.trek.mobile.proto.RuleOutcome
import dev.trek.mobile.proto.RuleTest
import dev.trek.mobile.proto.RuleVerdict
import dev.trek.mobile.proto.RulesList
import dev.trek.mobile.proto.SendMode
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.SetSettings
import dev.trek.mobile.proto.SettingsChange
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** The computer's settings and permission rules, as the iPhone's MacInterruptionSettingsTests and ComposerBarsTests. */
class ComputerSettingsTest {
    private fun settings(extra: String = ""): ComputerSettings = (ServerMessage.decode(
        """{"type":"settings","re":"9","default_agent":"claude-code","default_effort":"high","default_access":"auto-accept-edits","follow_up":"steer",
        "notifications":"banner","push":{"enabled":false,"when":"away","server":"https://ntfy.sh","topic":""},
        "auto_settle_days":3,"theme":"system","full_access":false,"session_approvals":false$extra}""",
    ) as ServerMessage.Settings).all!!

    private fun json(m: ClientMessage): JsonObject = wireJson.parseToJsonElement(m.encode(null)).jsonObject
    private fun JsonObject.text(key: String) = this[key]?.jsonPrimitive?.content

    @Test fun aNewComputerSendsThemAndAnOlderOneDoesnt() {
        val new = settings(""","resume_interrupted":true,"continue_on_other_account":false""")
        assertTrue(new.resume_interrupted == true && new.continue_on_other_account == false)
        val old = settings()
        assertTrue(old.resume_interrupted == null && old.continue_on_other_account == null && old.phone_rules == null)
    }

    @Test fun aChangeSaysOnlyWhatChanged() {
        val change = SettingsChange(resumeInterrupted = true)
        val sent = json(SetSettings(change))
        assertEquals(setOf("type", "resume_interrupted"), sent.keys)
        assertEquals("true", sent.text("resume_interrupted"))
        val shown = change.appliedTo(settings(""","resume_interrupted":false,"continue_on_other_account":false"""))
        assertTrue(shown.resume_interrupted == true && shown.continue_on_other_account == false)
    }

    /** Another agent starts on its own model; "" is the agent's default. */
    @Test fun aModelBelongsToItsAgent() {
        val picked = SettingsChange(defaultModel = "one").appliedTo(settings())
        assertEquals("one", picked.default_model)
        assertNull(SettingsChange(defaultModel = "").appliedTo(picked).default_model)
        assertNull(SettingsChange(defaultAgent = "codex").appliedTo(picked).default_model)
        assertEquals("one", SettingsChange(followUp = SendMode.queue).appliedTo(picked).default_model)
        val checks = SettingsChange(sendFailedChecks = ProjectSwitch("p", true))
        assertEquals(listOf("p"), checks.appliedTo(settings(""","send_failed_checks":[]""")).send_failed_checks)
        assertNull("a computer that doesn't have it", checks.appliedTo(settings()).send_failed_checks)
    }

    @Test fun theRulesAreReadTriedAndWritten() {
        val list = (ServerMessage.decode(
            """{"type":"rules","re":"3","rules":[{"kind":"command","pattern":"rm","action":"deny"},{"kind":"newer_kind","pattern":"x","action":"allow"}],"editable":false}""",
        ) as ServerMessage.Reply).read<RulesList>()
        assertEquals(Rule(RuleKind.command, "rm", RuleVerdict.deny), list.rules.first())
        assertEquals("Deny command “rm”", list.rules.first().shown)
        assertEquals("a kind it doesn't know still reads", 2, list.rules.size)
        assertFalse(list.editable)
        val add = json(DoRuleAction(Rule(RuleKind.edit, "~/.ssh/**", RuleVerdict.deny)))
        assertTrue(add.text("type") == "rule_action" && add.text("action") == "add" && add["rule"]!!.jsonObject.text("kind") == "edit")
        assertEquals("0", json(DoRuleAction(Rule(RuleKind.command, "rm", RuleVerdict.deny), 0)).text("index"))
        val tried = (ServerMessage.decode(
            """{"type":"rule_test","re":"6","kind":"command","text":"rm -rf build; echo done","decided_by":"Deny command “rm” decides.","rule":0,"levels":[{"level":"supervised","outcome":"refused"},{"level":"full-access","outcome":"refused"}]}""",
        ) as ServerMessage.Reply).read<RuleTest>()
        assertTrue(tried.rule == 0 && tried.levels.size == 2 && tried.levels[1].access == Access.Full)
        assertTrue(RuleTest(RuleKind.command, "ls").said.contains("level does"))
    }

    @Test fun theDemosRulesDecideAndChange() {
        val demo = DemoSettings()
        fun rules() = (demo.answer(GetRules) as ServerMessage.Reply).read<RulesList>().rules
        val refused = demo.test(RuleKind.command, "echo a; rm -rf build")
        assertTrue(refused.levels.all { it.outcome == RuleOutcome.refused } && refused.said.contains("because this line runs “rm -rf build”"))
        assertNull(demo.test(RuleKind.command, "ls").decided_by)
        val had = rules()
        demo.answer(DoRuleAction(had[0], 0))
        assertEquals(had.drop(1), rules())
        // The list as it was: it isn't at that place any more.
        assertThrows(RequestFailed::class.java) { demo.answer(DoRuleAction(had[0], 0)) }
    }

    @Test fun aModelIsNamedFromItsId() {
        assertEquals("Opus 5.5", ModelNaming.display("claude-opus-5-5"))
        assertEquals("Haiku 4.5", ModelNaming.display("claude-haiku-4-5-20251001"))
        assertEquals("GPT-5.6 Sol", ModelNaming.display("gpt-5.6-sol"))
        assertEquals("Kimi K3", ModelNaming.display("kimi-k3"))
    }
}
