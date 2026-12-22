package dev.trek.mobile.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.ui.phone.ChatGPTPlanRow
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.phone.PhoneAgents
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.AppModel.Companion.NEW_THREAD_DRAFT
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.model.NewThreadDefaults
import dev.trek.mobile.model.StudyKind
import dev.trek.mobile.model.needsUpdateLine
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.proto.ProjectSummary
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.integrations.serves
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * "What are we building?", as Trek on iPhone asks it: the task in a glass card at the foot, with
 * chips for the computer, the project (or none), the agent and model (the computer's own "New
 * thread" defaults until one is picked here) and, in a git project, a worktree or the folder itself.
 */
@Composable
fun NewThreadScreen(model: AppModel, onBack: () -> Unit, onStarted: (String) -> Unit, startStudy: StudyKind? = null, startOn: String? = null, onSetUp: () -> Unit = {}) {
    val ui by model.ui.collectAsStateWithLifecycle()
    val c = Trek.colors
    val view = LocalView.current
    val snack = remember { SnackbarHostState() }
    LaunchedEffect(Unit) { model.notices.collect { snack.showSnackbar(it) } }

    val hosts = ui.hosts
    // The machine it opened on stays its machine: one dropping off mustn't move it to another.
    var hostId by rememberSaveable { mutableStateOf(startOn ?: model.mainHost()) }
    val host = hosts.firstOrNull { it.hostId == hostId }
        ?: hosts.firstOrNull { it.state is ConnectionState.Connected } ?: hosts.firstOrNull()
    val onPhone = host?.isPhone == true
    // This phone has no model yet: setting one up is the way to start.
    val needsModel = onPhone && ui.agents[host?.hostId].isNullOrEmpty()
    val projects = host?.let { ui.projects[it.hostId] }.orEmpty()
    val agents = host?.let { ui.agents[it.hostId] }.orEmpty()

    // Null: not picked here, so the first project. "": no project.
    var projectId by rememberSaveable(host?.hostId) { mutableStateOf<String?>(null) }
    val project = if (projectId == "") null else projects.firstOrNull { it.id == projectId } ?: projects.firstOrNull()
    var agentKey by rememberSaveable(host?.hostId) { mutableStateOf<String?>(null) }
    val agent = agents.firstOrNull { it.key == agentKey } ?: NewThreadDefaults.agent(agents, host?.defaultAgent)
    // The computer's default model holds until an agent or model is picked here.
    var modelPicked by rememberSaveable(host?.hostId) { mutableStateOf(false) }
    var modelId by rememberSaveable(host?.hostId) { mutableStateOf<String?>(null) }
    val modelNow = if (modelPicked) modelId else NewThreadDefaults.model(agent, host?.defaultAgent, host?.defaultModel)
    // What the chip names: the model picked, else the agent's own default, as the iPhone does.
    val shownModel = modelNow ?: agent?.default_model
    val modelLabel = agent?.models?.firstOrNull { it.id == shownModel }?.label?.ifEmpty { null } ?: shownModel ?: agent?.name ?: "Agent"
    var worktree by rememberSaveable { mutableStateOf(true) }
    var text by rememberSaveable { mutableStateOf(model.draft(NEW_THREAD_DRAFT)) }
    var busy by remember { mutableStateOf(false) }
    // A study session of this kind instead of a thread in a project.
    var studyKey by rememberSaveable { mutableStateOf(startStudy?.key) }
    val study = if (onPhone) null else StudyKind.of(studyKey)
    val noStudyHere = study != null && host != null && !host.serves("study")

    val connected = host?.state is ConnectionState.Connected
    val blocker = when {
        host == null -> "No machine is paired."
        needsModel -> "Set up a model first."
        !connected -> "${host.name} isn't connected. Start the thread once it is."
        agent == null -> "${host.name} hasn't listed its agents yet."
        noStudyHere -> host.needsUpdateLine("Study")
        else -> null
    }
    val ready = blocker == null && text.isNotBlank() && !busy

    fun start() {
        val h = host ?: return
        val a = agent ?: return
        val words = text.trim()
        if (words.isEmpty() || busy) return
        model.beforeSharing(h.hostId, AgentRef(a.key, a.name, a.logo)) {
        if (busy) return@beforeSharing
        busy = true
        Haptics.confirm(view)
        // Started from the app's own scope: once the computer has it the draft goes, even if this
        // screen was closed meanwhile.
        model.newThreadLater(
            hostId = h.hostId,
            projectId = if (study != null) "" else project?.id ?: "",
            agent = a.key,
            model = modelNow,
            text = words,
            worktree = study == null && worktree && project?.is_repo == true,
            study = study,
        ) { result ->
            busy = false
            result.onSuccess(onStarted).onFailure { Haptics.reject(view) }
        }
        }
    }

    val hint = study?.placeholder ?: "Describe the task"
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }

    Box(Modifier.fillMaxSize().background(c.window)) {
        ArtBackdrop(ArtSurface.NEW_THREAD, 520.dp)
        Column(Modifier.fillMaxSize().imePadding().navigationBarsPadding().statusBarsPadding().padding(top = BarHeight)) {
            Spacer(Modifier.weight(1f))
            Column(
                Modifier.fillMaxWidth().padding(horizontal = 24.dp),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Box(contentAlignment = Alignment.Center) {
                    // The mark's soft glow, a shadow on the iPhone: it takes no room.
                    Image(painterResource(trekMark()), null, Modifier.size(50.dp).drawBehind {
                        val glow = Color(0xFFFF7A3D)
                        val r = 46.dp.toPx()
                        drawCircle(Brush.radialGradient(0f to glow.copy(alpha = 0.22f), 0.45f to glow.copy(alpha = 0.12f), 0.75f to glow.copy(alpha = 0.035f), 1f to glow.copy(alpha = 0f), center = center, radius = r), r)
                    })
                }
                Text(
                    if (study == null) "What are we building?" else "What are we studying?", style = TrekType.inter(28f, FontWeight.SemiBold).copy(letterSpacing = (-0.5).sp),
                    color = c.label, textAlign = TextAlign.Center, modifier = Modifier.semantics { heading() },
                )
                if (host != null) Text(
                    if (study == null) "Runs on ${if (onPhone) "this ${ThisDevice.NOUN}" else host.name}" else "${study.blurb}. The tutor asks on cards you answer here; it runs on ${host.name}.",
                    style = TrekType.subheadline, color = c.muted, textAlign = TextAlign.Center,
                )
                val phone = model.phone
                if (phone != null && onPhone && agent?.key == PhoneAgents.CHATGPT) {
                    val plan by phone.accounts.state.collectAsStateWithLifecycle()
                    ChatGPTPlanRow(plan.limited, compact = true)
                }
                if (needsModel) EmberButton("Set up a model on this ${ThisDevice.NOUN}", onSetUp, Modifier.testTag("set-up-model"), icon = R.drawable.ic_key)
                else blocker?.let {
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                        Icon(painterResource(if (noStudyHere) R.drawable.ic_arrow_down_circle else R.drawable.ic_wifi_exclamationmark), null, tint = c.caution, modifier = Modifier.size(sym(13f)))
                        Text(it, style = TrekType.footnote, color = c.caution, textAlign = TextAlign.Center, modifier = Modifier.testTag("cant-start"))
                    }
                }
            }
            Spacer(Modifier.weight(1f))
            // The task, and what it starts with.
            Column(
                Modifier.padding(start = 14.dp, end = 14.dp, bottom = 10.dp).fillMaxWidth()
                    .glass(RoundedCornerShape(26.dp)).padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Box(Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(start = 6.dp, end = 6.dp, top = 6.dp)) {
                    if (text.isEmpty()) Text(hint, color = c.muted, style = TrekType.body)
                    BasicTextField(
                        text, { text = it; model.keepDraft(NEW_THREAD_DRAFT, it) },
                        // Named by the placeholder while empty; once typed, TalkBack reads the words.
                        Modifier.fillMaxWidth().focusRequester(focus).testTag("task").semantics { if (text.isEmpty()) contentDescription = hint },
                        textStyle = TrekType.body.copy(color = c.text),
                        cursorBrush = SolidColor(c.text),
                        maxLines = 8,
                    )
                }
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(
                        Modifier.weight(1f).horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        if (hosts.size > 1 && host != null) {
                            MenuChip(
                                "Computer: ${host.name}", "pick-computer",
                                label = {
                                    Icon(painterResource(R.drawable.ic_laptopcomputer), null, tint = c.text, modifier = Modifier.requiredSize(sym(13f, 1.45f)))
                                    ChipText(host.name)
                                },
                            ) { close ->
                                for (h in hosts) MenuRow(h.name, h.hostId == host.hostId) { hostId = h.hostId; close() }
                            }
                        }
                        if (!onPhone) MenuChip(
                            "Study: ${study?.label ?: "off"}", "pick-study", selected = study != null, arrow = false,
                            label = {
                                Icon(painterResource(R.drawable.lucide_graduation_cap), null, tint = if (study != null) c.accent else c.muted, modifier = Modifier.size(14.dp))
                                ChipText(study?.label ?: "Study")
                            },
                        ) { close ->
                            MenuRow("Off", study == null, lead = { StudyLead(R.drawable.ic_hammer) }) { studyKey = null; close() }
                            for (k in StudyKind.entries) {
                                MenuRow(k.label, study == k, tag = "study-${k.key}", lead = { StudyLead(R.drawable.lucide_graduation_cap) }) { studyKey = k.key; close() }
                            }
                        }
                        // A session works in the learner's study folder: no project or worktree to pick.
                        if (host != null && study == null && !onPhone) {
                            MenuChip(
                                "Project: ${project?.name ?: "No project"}", "pick-project",
                                label = {
                                    if (project != null) {
                                        ProjectBadge(project.hue, project.monogram.ifEmpty { project.name }, 18.dp)
                                        ChipText(project.name)
                                    } else {
                                        Icon(painterResource(R.drawable.ic_tray), null, tint = c.text, modifier = Modifier.size(sym(13f)))
                                        ChipText("No project")
                                    }
                                },
                            ) { close ->
                                for (p in projects) MenuRow(p.name, p.id == project?.id, lead = { ProjectLead(p) }) { projectId = p.id; close() }
                                MenuRow("No project", project == null, lead = {
                                    Icon(painterResource(R.drawable.ic_tray), null, tint = c.text, modifier = Modifier.size(sym(15f)))
                                }) { projectId = ""; close() }
                            }
                        }
                        if (agent != null) {
                            MenuChip(
                                "Model: $modelLabel", "pick-agent",
                                label = {
                                    AgentLogo(agent.logo ?: agent.key, 17.dp)
                                    ChipText(modelLabel)
                                },
                            ) { close ->
                                agents.forEachIndexed { i, a ->
                                    if (i > 0) HorizontalDivider(color = c.border, modifier = Modifier.padding(vertical = 4.dp))
                                    Row(
                                        Modifier.padding(horizontal = 16.dp, vertical = 6.dp),
                                        horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        AgentLogo(a.logo ?: a.key, 16.dp)
                                        Text(a.name.ifEmpty { a.key }, style = TrekType.inter(13f, FontWeight.SemiBold), color = c.muted)
                                    }
                                    val on = a.key == agent.key
                                    MenuRow("Default", on && modelNow == null, tag = "model-${a.key}-default") {
                                        agentKey = a.key; modelPicked = true; modelId = null; close()
                                    }
                                    for (m in a.models) {
                                        MenuRow(m.label.ifEmpty { m.id }, on && modelNow == m.id, tag = "model-${a.key}-${m.id}") {
                                            agentKey = a.key; modelPicked = true; modelId = m.id; close()
                                        }
                                    }
                                }
                            }
                        }
                        if (study == null && project?.is_repo == true) {
                            Chip(
                                if (worktree) "Worktree: new" else "Worktree: off, works in the project's folder", "worktree",
                                selected = worktree, onClick = { worktree = !worktree },
                            ) {
                                Icon(painterResource(if (worktree) R.drawable.ic_arrow_triangle_branch else R.drawable.ic_laptopcomputer), null, tint = c.text, modifier = Modifier.requiredSize(sym(13f, if (worktree) 1.2f else 1.45f)))
                                ChipText(if (worktree) "New worktree" else "Local")
                            }
                        }
                    }
                    val source = remember { MutableInteractionSource() }
                    Box(
                        Modifier.size(36.dp).pressable(source, small = true).clip(CircleShape)
                            .background(if (ready) c.ember else c.muted.copy(alpha = 0.35f))
                            .clickable(source, indication = null, role = Role.Button, enabled = ready, onClick = ::start)
                            .semantics { contentDescription = "Start thread" }
                            .testTag("start"),
                        contentAlignment = Alignment.Center,
                    ) {
                        if (busy) CircularProgressIndicator(Modifier.size(16.dp), color = c.onEmber, strokeWidth = 2.dp)
                        else Icon(painterResource(R.drawable.ic_arrow_up), null, tint = c.onEmber, modifier = Modifier.size(sym(16f)))
                    }
                }
            }
        }
        TopGround(under = false, title = if (study == null) "New thread" else "Study", showTitle = true, leading = {
            GlassCircle(R.drawable.ic_xmark, "Close", onBack, Modifier.testTag("back"))
        })
        Toasts(snack)
    }
}

/** A chip on a neutral wash (the computer's composer pills), a shade darker when on. */
@Composable
private fun Chip(description: String, tag: String, selected: Boolean = false, onClick: () -> Unit, content: @Composable RowScope.() -> Unit) {
    val source = remember { MutableInteractionSource() }
    Row(
        Modifier.height(36.dp).pressable(source).clip(CircleShape)
            .background(Trek.colors.text.copy(alpha = if (selected) 0.12f else 0.06f))
            .clickable(source, indication = null, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = description }
            .padding(horizontal = 12.dp).testTag(tag),
        horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically, content = content,
    )
}

@Composable
private fun ChipText(text: String) =
    Text(text, style = TrekType.inter(15f, FontWeight.Medium), color = Trek.colors.text, maxLines = 1, overflow = TextOverflow.Ellipsis)

/** A chip that opens a menu of choices. */
@Composable
private fun MenuChip(
    description: String, tag: String, selected: Boolean = false, arrow: Boolean = true,
    label: @Composable RowScope.() -> Unit,
    items: @Composable (close: () -> Unit) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        Chip(description, tag, selected, onClick = { open = true }) {
            label()
            if (arrow) Icon(painterResource(R.drawable.ic_chevron_down), null, tint = Trek.colors.muted, modifier = Modifier.size(sym(9f)))
        }
        DropdownMenu(open, { open = false }, shape = RoundedCornerShape(16.dp), containerColor = Trek.colors.raised) {
            items { open = false }
        }
    }
}

@Composable
private fun MenuRow(text: String, chosen: Boolean, tag: String? = null, lead: (@Composable () -> Unit)? = null, onClick: () -> Unit) {
    val c = Trek.colors
    DropdownMenuItem(
        text = { Text(text, style = TrekType.body, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        leadingIcon = lead,
        trailingIcon = if (chosen) {
            { Icon(painterResource(R.drawable.ic_checkmark), null, tint = c.text, modifier = Modifier.size(sym(15f))) }
        } else null,
        onClick = onClick,
        modifier = (if (tag != null) Modifier.testTag(tag) else Modifier).semantics { selected = chosen },
    )
}

@Composable
private fun StudyLead(icon: Int) = Icon(painterResource(icon), null, tint = Trek.colors.text, modifier = Modifier.size(16.dp))

@Composable
private fun ProjectLead(p: ProjectSummary) = ProjectBadge(p.hue, p.monogram.ifEmpty { p.name }, 18.dp)
