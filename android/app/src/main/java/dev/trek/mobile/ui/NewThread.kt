package dev.trek.mobile.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SheetValue
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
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
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.AppModel.Companion.NEW_THREAD_DRAFT
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.model.ModelNaming
import dev.trek.mobile.model.NewThreadStart
import dev.trek.mobile.model.StudyKind
import dev.trek.mobile.model.needsUpdateLine
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.proto.Access
import dev.trek.mobile.proto.effortLabel
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.placeholder
import dev.trek.mobile.ui.integrations.serves
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** From this text size on, the field's hint is two words. */
private const val LARGE_TEXT = 1.6f

/**
 * "What are we building?", as Trek on iPhone asks it: a sheet over the screen it was opened from,
 * with the task in a glass card at the foot and chips for what it starts with: the computer (when
 * several are paired), a study session, the project (or none), the agent, model and effort (the
 * computer's own "New thread" defaults until one is picked here), how freely it acts, Plan first
 * and, in a git project, a worktree or the folder itself.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NewThreadSheet(model: AppModel, onClosed: () -> Unit, onStarted: (String) -> Unit, startStudy: StudyKind? = null) {
    val c = Trek.colors
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    val activity = LocalContext.current as? FragmentActivity
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(Unit) {
        // Typed into at once, as soon as the sheet is up.
        snapshotFlow { sheet.currentValue }.first { it == SheetValue.Expanded }
        if (runCatching { focus.requestFocus() }.isSuccess) keyboard?.show()
    }
    val statusBar = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val high = maxHeight - statusBar - 8.dp
        ModalBottomSheet(
            onDismissRequest = onClosed, sheetState = sheet, containerColor = c.window, dragHandle = null, contentWindowInsets = { WindowInsets(0) },
            shape = RoundedCornerShape(topStart = 38.dp, topEnd = 38.dp), scrimColor = Color.Black.copy(alpha = if (c.dark) 0.48f else 0.2f),
        ) {
            Box(Modifier.fillMaxWidth().height(high).consumeWindowInsets(WindowInsets.statusBars).testTag("new-thread-sheet")) {
                NewThreadBody(
                    model, focus, activity, startStudy,
                    onClose = { scope.launch { sheet.hide(); onClosed() } },
                    onStarted = { scope.launch { sheet.hide(); onStarted(it) } },
                )
            }
        }
    }
}

@Composable
private fun NewThreadBody(
    model: AppModel, focus: FocusRequester, activity: FragmentActivity?, startStudy: StudyKind?, onClose: () -> Unit, onStarted: (String) -> Unit,
) {
    val ui by model.ui.collectAsStateWithLifecycle()
    val c = Trek.colors
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    val snack = remember { SnackbarHostState() }
    CollectToasts(model.notices, snack)

    val hosts = ui.hosts
    var hostId by rememberSaveable { mutableStateOf<String?>(null) }
    val host = hosts.firstOrNull { it.hostId == hostId }
        ?: hosts.firstOrNull { it.state is ConnectionState.Connected } ?: hosts.firstOrNull()
    // The computer it opened on stays its computer: one dropping off mustn't move it.
    LaunchedEffect(host?.hostId) { if (hostId == null) hostId = host?.hostId }
    val projects = host?.let { ui.projects[it.hostId] }.orEmpty()
    val agents = host?.let { ui.agents[it.hostId] }.orEmpty()

    // Null: not picked here, so the first project. "": no project.
    var projectId by rememberSaveable(host?.hostId) { mutableStateOf<String?>(null) }
    val project = if (projectId == "") null else projects.firstOrNull { it.id == projectId } ?: projects.firstOrNull()

    // The computer's own defaults hold until an agent, model or effort is picked here.
    var picked by rememberSaveable(host?.hostId) { mutableStateOf(false) }
    var pickedAgent by rememberSaveable(host?.hostId) { mutableStateOf<String?>(null) }
    var pickedModel by rememberSaveable(host?.hostId) { mutableStateOf<String?>(null) }
    var pickedEffort by rememberSaveable(host?.hostId) { mutableStateOf<String?>(null) }
    val now = if (picked) NewThreadStart.Choice(pickedAgent, pickedModel, pickedEffort)
    else NewThreadStart.choice(agents, host?.defaultAgent, host?.defaultModel, host?.defaultEffort)
    fun pick(choice: NewThreadStart.Choice) {
        pickedAgent = choice.agent
        pickedModel = choice.model
        pickedEffort = choice.effort
        picked = true
    }
    val agent = agents.firstOrNull { it.key == now.agent } ?: agents.firstOrNull()
    val runs = ModelNaming.current(now.model, agent)
    val modelLabel = runs?.name ?: agent?.name ?: "Agent"

    var accessWire by rememberSaveable { mutableStateOf<String?>(null) }
    val mayRunFree = host != null && host.hostId in ui.fullAccess
    // Full access picked for one computer doesn't follow to one that locks it.
    val access = Access.entries.firstOrNull { it.wire == accessWire }?.takeIf { it != Access.Full || mayRunFree }
    var plan by rememberSaveable { mutableStateOf(false) }
    var worktree by rememberSaveable { mutableStateOf(true) }
    var text by rememberSaveable { mutableStateOf(model.draft(NEW_THREAD_DRAFT)) }
    var busy by remember { mutableStateOf(false) }
    var choosingModel by rememberSaveable { mutableStateOf(false) }
    // A study session of this kind instead of a thread in a project.
    var studyKey by rememberSaveable { mutableStateOf(startStudy?.key) }
    val study = StudyKind.of(studyKey)
    val noStudyHere = study != null && host != null && !host.serves("study")

    val blocker = when {
        host == null -> "No machine is paired."
        !host.connected -> "${host.name} isn't connected. Start the thread once it is."
        agent == null -> "${host.name} hasn't listed its agents yet."
        noStudyHere -> host.needsUpdateLine("Study")
        else -> null
    }
    val canStart = blocker == null && text.isNotBlank()

    fun start() {
        val h = host ?: return
        val a = agent ?: return
        if (!canStart || busy) return
        busy = true
        Haptics.confirm(view)
        // Started from the app's own scope: once the computer has it the draft goes, even if this
        // sheet was closed meanwhile.
        model.newThreadLater(
            hostId = h.hostId,
            projectId = if (study != null) "" else project?.id ?: "",
            agent = a.key,
            model = runs?.id,
            text = text.trim(),
            worktree = study == null && worktree && project?.is_repo == true,
            study = study,
            effort = now.effort,
            access = access.takeIf { study == null },
            plan = plan && study == null,
        ) { result ->
            busy = false
            result.onSuccess(onStarted).onFailure { Haptics.reject(view) }
        }
    }

    val hint = study?.placeholder ?: if (LocalDensity.current.fontScale >= LARGE_TEXT) "The task" else "Describe the task"
    ArtBackdrop(ArtSurface.NEW_THREAD, 520.dp)
    Column(Modifier.fillMaxSize().imePadding().navigationBarsPadding().padding(top = BarHeight + 10.dp)) {
        Spacer(Modifier.weight(1f))
        Column(
            Modifier.fillMaxWidth().padding(horizontal = 24.dp),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Box(Modifier.size(50.dp), contentAlignment = Alignment.Center) {
                Image(
                    painterResource(R.drawable.trek_mark), null,
                    Modifier.size(50.dp).drawWithContent {
                        // Its glow spreads past the mark without taking room.
                        val r = 55.dp.toPx()
                        drawCircle(Brush.radialGradient(listOf(Glow.copy(alpha = 0.3f), Glow.copy(alpha = 0f)), center, r), r, center)
                        drawContent()
                    },
                )
            }
            AnimatedContent(study == null, transitionSpec = { fadeIn(tween(200)) togetherWith fadeOut(tween(200)) }, label = "question") { building ->
                Text(
                    if (building) "What are we building?" else "What are we studying?",
                    style = TrekType.inter(28f, FontWeight.SemiBold).copy(letterSpacing = (-0.5).sp),
                    color = c.label, textAlign = TextAlign.Center, modifier = Modifier.semantics { heading() },
                )
            }
            if (host != null) Text(
                if (study == null) "Runs on ${host.name}" else "${study.blurb}. The tutor asks on cards you answer here; it runs on ${host.name}.",
                style = TrekType.subheadline, color = c.muted, textAlign = TextAlign.Center,
            )
            blocker?.let {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(painterResource(if (noStudyHere) R.drawable.lucide_download else R.drawable.lucide_wifi_off), null, tint = c.caution, modifier = Modifier.size(14.dp))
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
            Box(Modifier.fillMaxWidth().padding(start = 6.dp, end = 6.dp, top = 6.dp)) {
                if (text.isEmpty()) Text(hint, color = c.placeholder, style = TrekType.body)
                BasicTextField(
                    text, { text = it; model.keepDraft(NEW_THREAD_DRAFT, it) },
                    // Named by the placeholder while empty; once typed, TalkBack reads the words.
                    Modifier.fillMaxWidth().focusRequester(focus).testTag("task").semantics { if (text.isEmpty()) contentDescription = hint },
                    textStyle = TrekType.body.copy(color = c.label),
                    cursorBrush = SolidColor(c.accent),
                    minLines = 2, maxLines = 8,
                )
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(
                    Modifier.weight(1f).fadingEnd().horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    if (hosts.size > 1 && host != null) MenuChip(
                        "Machine: ${host.name}", "pick-computer",
                        label = {
                            MachineMark(host.kind, 13.dp, label = null)
                            ChipText(host.name)
                        },
                    ) { close ->
                        for (h in hosts) CheckRow(h.kind.word?.let { "${h.name} · $it" } ?: h.name, h.hostId == host.hostId) { hostId = h.hostId; close() }
                    }
                    MenuChip(
                        "Study: ${study?.label ?: "off"}", "pick-study", selected = study != null,
                        label = {
                            ChipIcon(R.drawable.lucide_graduation_cap, if (study != null) c.accent else c.muted)
                            ChipText(study?.label ?: "Study")
                        },
                    ) { close ->
                        CheckRow("Off", study == null, R.drawable.lucide_hammer) { studyKey = null; close() }
                        for (k in StudyKind.entries) CheckRow(k.label, study == k, R.drawable.lucide_graduation_cap) { studyKey = k.key; close() }
                    }
                    // A session works in the learner's study folder: no project, access, plan or
                    // worktree to pick, as on the computer's Study screen.
                    if (host != null && study == null) MenuChip(
                        "Project: ${project?.name ?: "No project"}", "pick-project",
                        label = {
                            if (project != null) {
                                ProjectBadge(project.hue, project.monogram.ifEmpty { project.name }, 18.dp)
                                ChipText(project.name)
                            } else {
                                ChipIcon(R.drawable.lucide_inbox, c.text)
                                ChipText("No project")
                            }
                        },
                    ) { close ->
                        for (p in projects) CheckRow(p.name, p.id == project?.id) { projectId = p.id; close() }
                        CheckRow("No project", project == null, R.drawable.lucide_inbox) { projectId = ""; close() }
                    }
                    Chip("Model: $modelLabel", "pick-agent", onClick = { if (agent != null) choosingModel = true }) {
                        if (agent != null) AgentLogo(agent.logo ?: agent.key, 17.dp)
                        ChipText(modelLabel)
                        now.effort?.let { ChipText(effortLabel(it), c.muted) }
                        Icon(painterResource(R.drawable.lucide_chevron_down), null, tint = c.muted, modifier = Modifier.size(11.dp))
                    }
                    if (study == null) {
                        MenuChip(
                            "Access: ${access?.label ?: "Default"}", "pick-access",
                            label = {
                                ChipIcon(accessIcon(access ?: Access.AcceptEdits), if (access == Access.Full) c.caution else c.muted)
                                ChipText(access?.label ?: "Access")
                            },
                        ) { close ->
                            CheckRow("Default", access == null) { accessWire = null; close() }
                            for (a in Access.entries) if (a != Access.Full || mayRunFree) CheckRow(a.label, a == access, accessIcon(a)) {
                                close()
                                if (a != Access.Full || a == access) accessWire = a.wire
                                // As in a thread: the phone's owner says so first.
                                else if (activity != null) scope.launch {
                                    when (val r = DeviceOwner.confirm(activity, "Let ${agent?.name ?: "the agent"} run with no prompts and no sandbox")) {
                                        DeviceOwner.Result.Confirmed -> accessWire = a.wire
                                        DeviceOwner.Result.Cancelled -> Unit
                                        is DeviceOwner.Result.Refused -> model.notice(r.message)
                                    }
                                }
                            }
                        }
                        Chip(if (plan) "Plan first: on" else "Plan first: off", "plan", selected = plan, onClick = { plan = !plan }) {
                            ChipIcon(R.drawable.lucide_list_checks, if (plan) c.plan else c.muted)
                            ChipText("Plan")
                        }
                        if (project?.is_repo == true) Chip(if (worktree) "New worktree" else "Local", "worktree", onClick = { worktree = !worktree }) {
                            ChipIcon(if (worktree) R.drawable.lucide_git_branch else R.drawable.lucide_laptop, c.text)
                            ChipText(if (worktree) "New worktree" else "Local")
                        }
                    }
                }
                val source = remember { MutableInteractionSource() }
                Box(
                    Modifier.size(36.dp).pressable(source, small = true).clip(CircleShape)
                        .background(if (canStart) c.ember else c.muted.copy(alpha = 0.35f))
                        .clickable(source, indication = null, role = Role.Button, enabled = canStart && !busy, onClick = ::start)
                        .semantics { contentDescription = "Start thread" }
                        .testTag("start"),
                    contentAlignment = Alignment.Center,
                ) { Icon(painterResource(R.drawable.lucide_arrow_up), null, tint = c.onEmber, modifier = Modifier.size(20.dp)) }
            }
        }
    }
    Box(Modifier.fillMaxSize().padding(top = 10.dp)) {
        TopGround(under = false, title = if (study == null) "New thread" else "Study", showTitle = true, leading = {
            GlassCircle(R.drawable.lucide_x, "Close", onClose, Modifier.testTag("back"))
        })
        Toasts(snack)
    }

    if (choosingModel && agent != null) ModelPickerSheet(
        agents, agent.key, now.model, now.effort,
        onModel = { a, m -> pick(now.copy(agent = a, model = m)) },
        onEffort = { pick(now.copy(agent = agent.key, effort = it)) },
        onDismiss = { choosingModel = false },
    )
}

private val Glow = Color(0xFFFF7A3D)

/** What scrolls past the end fades out before the send button. */
private fun Modifier.fadingEnd() = graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
    drawContent()
    drawRect(Brush.horizontalGradient(0f to Color.Black, 0.88f to Color.Black, 1f to Color.Transparent), blendMode = BlendMode.DstIn)
}

/** A chip on a neutral wash (the computer's composer pills), a shade darker when on. */
@Composable
private fun Chip(description: String, tag: String, selected: Boolean = false, onClick: () -> Unit, content: @Composable RowScope.() -> Unit) {
    val source = remember { MutableInteractionSource() }
    Row(
        Modifier.heightIn(min = 36.dp).pressable(source).clip(CircleShape)
            .background(Trek.colors.text.copy(alpha = if (selected) 0.12f else 0.06f))
            .clickable(source, indication = null, role = Role.Button, onClick = onClick)
            .semantics(mergeDescendants = true) { contentDescription = description; this.selected = selected }
            .padding(horizontal = 12.dp).testTag(tag),
        horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically, content = content,
    )
}

@Composable
private fun ChipText(text: String, color: Color = Trek.colors.text) =
    Text(text, style = TrekType.inter(15f, FontWeight.Medium), color = color, maxLines = 1, overflow = TextOverflow.Ellipsis)

@Composable
private fun ChipIcon(icon: Int, tint: Color) = Icon(painterResource(icon), null, tint = tint, modifier = Modifier.size(16.dp))

/** A chip that opens a menu of choices. */
@Composable
private fun MenuChip(
    description: String, tag: String, selected: Boolean = false,
    label: @Composable RowScope.() -> Unit, items: @Composable ColumnScope.(close: () -> Unit) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        Chip(description, tag, selected, onClick = { open = true }, content = label)
        TrekMenu(open, { open = false }) { items { open = false } }
    }
}
