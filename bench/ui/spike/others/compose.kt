//// 01_counter
@Composable
fun Counter() {
    var n by remember { mutableStateOf(0) }
    Column {
        Text("Count: $n")
        Row {
            Button(onClick = { n++ }) { Text("+") }
            Button(onClick = { n-- }, enabled = n > 0) { Text("-") }
        }
    }
}
//// 02_toggle
@Composable
fun Prefs() {
    var on by remember { mutableStateOf(false) }
    Column {
        Row {
            Text("Notifications")
            Switch(checked = on, onCheckedChange = { on = it })
        }
        Text(if (on) "Notifications are on" else "Notifications are off")
    }
}
//// 03_todo
data class Todo(val text: String, val done: Boolean = false)

@Composable
fun Todos() {
    var todos by remember { mutableStateOf(listOf<Todo>()) }
    var draft by remember { mutableStateOf("") }
    Column {
        TextField(value = draft, onValueChange = { draft = it }, label = { Text("New todo") })
        Button(onClick = {
            todos = todos + Todo(draft.trim())
            draft = ""
        }, enabled = draft.isNotBlank()) { Text("Add") }
        LazyColumn {
            items(todos, key = { it.text }) { t ->
                Row {
                    Checkbox(checked = t.done, onCheckedChange = { c ->
                        todos = todos.map { if (it == t) it.copy(done = c) else it }
                    })
                    Text(t.text)
                    Button(onClick = { todos = todos - t }) { Text("Remove: ${t.text}") }
                }
            }
        }
        Text("${todos.count { !it.done }} left")
    }
}
//// 04_validate
@Composable
fun Signup() {
    var name by remember { mutableStateOf("") }
    val verdict = when {
        name.isEmpty() -> "Enter a username"
        name.length < 3 -> "Too short"
        " " in name -> "No spaces"
        else -> "OK"
    }
    Column {
        TextField(value = name, onValueChange = { name = it }, label = { Text("Username") })
        Text(verdict)
    }
}
//// 05_shared
@Composable
fun Fruit() {
    var a by remember { mutableStateOf(0) }
    var b by remember { mutableStateOf(0) }
    Column {
        Row {
            Text("Apples")
            Button(onClick = { a-- }, enabled = a > 0) { Text("-") }
            Text("$a")
            Button(onClick = { a++ }, enabled = a < 9) { Text("+") }
        }
        Row {
            Text("Pears")
            Button(onClick = { b-- }, enabled = b > 0) { Text("-") }
            Text("$b")
            Button(onClick = { b++ }, enabled = b < 9) { Text("+") }
        }
        Text("Total: ${a + b}")
        Button(onClick = { a = 0; b = 0 }, enabled = a + b > 0) { Text("Reset") }
    }
}
//// 06_temperature
@Composable
fun Temp() {
    var c by remember { mutableStateOf("0") }
    var f by remember { mutableStateOf("32") }
    Column {
        TextField(value = c, label = { Text("Celsius") }, onValueChange = {
            c = it
            it.toIntOrNull()?.let { x -> f = (x * 9 / 5 + 32).toString() }
        })
        TextField(value = f, label = { Text("Fahrenheit") }, onValueChange = {
            f = it
            it.toIntOrNull()?.let { x -> c = ((x - 32) * 5 / 9).toString() }
        })
    }
}
//// 07_filter
@Composable
fun Fruits() {
    val all = listOf("Apple", "Banana", "Cherry", "Grape", "Mango")
    var q by remember { mutableStateOf("") }
    val shown = all.filter { it.contains(q, ignoreCase = true) }
    Column {
        TextField(value = q, onValueChange = { q = it }, label = { Text("Filter") })
        Text("${shown.size} shown")
        LazyColumn { items(shown, key = { it }) { Text(it) } }
    }
}
//// 08_form
@Composable
fun SignupForm() {
    var name by remember { mutableStateOf("") }
    var email by remember { mutableStateOf("") }
    var msg by remember { mutableStateOf("") }
    Column {
        TextField(value = name, onValueChange = { name = it }, label = { Text("Name") })
        TextField(value = email, onValueChange = { email = it }, label = { Text("Email") })
        Button(onClick = {
            when {
                name.isBlank() -> msg = "Name required"
                "@" !in email -> msg = "Invalid email"
                else -> {
                    msg = "Thanks, ${name.trim()}"
                    name = ""
                    email = ""
                }
            }
        }) { Text("Submit") }
        if (msg.isNotEmpty()) Text(msg)
    }
}
//// 09_navigation
@Composable
fun Contacts() {
    val nav = rememberNavController()
    NavHost(nav, startDestination = "list") {
        composable("list") {
            Column {
                Text("Contacts")
                listOf("Ada", "Grace", "Linus").forEach { n ->
                    Button(onClick = { nav.navigate("detail/$n") }) { Text(n) }
                }
            }
        }
        composable("detail/{name}") { e ->
            Column {
                TextButton(onClick = { nav.popBackStack() }) { Text("Contacts") }
                Image(Icons.Default.Person, contentDescription = "Avatar")
                Text("Name: ${e.arguments?.getString("name")}")
            }
        }
    }
}
//// 10_fetch
sealed interface Load {
    object Loading : Load
    data class Ready(val text: String) : Load
    data class Failed(val error: String) : Load
}

@Composable
fun Greeting(client: HttpClient) {
    var attempt by remember { mutableStateOf(0) }
    var state by remember { mutableStateOf<Load>(Load.Loading) }
    LaunchedEffect(attempt) {
        state = Load.Loading
        state = try {
            Load.Ready(client.get("/greeting").bodyAsText())
        } catch (e: Exception) {
            Load.Failed(e.message ?: "error")
        }
    }
    Column {
        when (val s = state) {
            is Load.Loading -> Text("Loading...")
            is Load.Ready -> Text("Hello: ${s.text}")
            is Load.Failed -> {
                Text("Failed: ${s.error}")
                Button(onClick = { attempt++ }) { Text("Retry") }
            }
        }
    }
}
//// 11_stopwatch
@Composable
fun Watch() {
    var ms by remember { mutableStateOf(0) }
    var running by remember { mutableStateOf(false) }
    LaunchedEffect(running) {
        while (running) {
            delay(100)
            ms += 100
        }
    }
    Column {
        Text("${ms / 1000}.${ms % 1000 / 100} s")
        Button(onClick = { running = !running }) { Text(if (running) "Stop" else "Start") }
        Button(onClick = { ms = 0; running = false }) { Text("Reset") }
    }
}
//// 12_tictactoe
fun winner(b: List<String>): String {
    val lines = listOf(
        listOf(0, 1, 2), listOf(3, 4, 5), listOf(6, 7, 8), listOf(0, 3, 6),
        listOf(1, 4, 7), listOf(2, 5, 8), listOf(0, 4, 8), listOf(2, 4, 6),
    )
    for (l in lines) if (b[l[0]] != "" && b[l[0]] == b[l[1]] && b[l[1]] == b[l[2]]) return b[l[0]]
    return ""
}

@Composable
fun Game() {
    var board by remember { mutableStateOf(List(9) { "" }) }
    var turn by remember { mutableStateOf("X") }
    val w = winner(board)
    Column {
        Text(if (w != "") "Winner: $w" else if ("" !in board) "Draw" else "Turn: $turn")
        for (r in 0..2) Text((0..2).joinToString("|") { board[r * 3 + it].ifEmpty { "." } })
        for (i in 0..8) {
            Button(onClick = {
                board = board.toMutableList().also { it[i] = turn }
                turn = if (turn == "X") "O" else "X"
            }, enabled = board[i] == "" && w == "") { Text("cell ${i + 1}") }
        }
        Button(onClick = { board = List(9) { "" }; turn = "X" }) { Text("New game") }
    }
}
