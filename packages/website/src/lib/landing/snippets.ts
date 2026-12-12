/**
 * The Fa code shown on the landing page.
 * Every snippet must parse: run `bun run check:snippets` after changing one.
 */

export const heroFiles = [
	{
		name: "memory.fa",
		pitch: "Memory safe, without a garbage collector or lifetimes.",
		code: `type Point = { x: Integer, y: Integer }

-- fine-grained mutation tracking
function shift = (point: Point) mutates point.x => {
	point.x += 1
}

mutable points: Array<Point> = [{ x = 1, y = 2 }, { x = 5, y = 6 }]

let copied = points[0] -- objects are copied
use first = points[0] -- unless aliased with \`use\`
use last = points[1]
shift(first) -- parameters are references
first.x += last.x -- unlike Rust, this is valid Fa

let backup = copy points -- collections are only copied explicitly
points.clear() -- invalidates \`first\` and \`last\`

console.log(first.x) -- ❌ \`first\` designates an element that no longer exists`,
		diagnostic: {
			kind: "error" as const,
			message: "`first` was invalidated by `points.clear` (line 17)",
			location: "memory.fa:19:13",
			help: "declare it again with `use first = points[0]`",
		},
	},
	{
		name: "errors.fa",
		pitch: "Every error is typed, declared and handled.",
		code: `type LoginError = Errors { UnknownUser, WrongPassword }

-- the signature says how a call can fail
function login = (name: String, password: String): String throws LoginError => {
	if name != "ana" {
		throw LoginError.UnknownUser
	}
	if password != "secret" {
		throw LoginError.WrongPassword
	}
	"Welcome, {name}!"
}

-- handle every case with \`catch\`, or propagate with \`try\`
let message = login("ana", "1234") catch error => when error is {
	LoginError.UnknownUser => "Who are you?"
	LoginError.WrongPassword => "Wrong password"
}`,
		diagnostic: {
			kind: "success" as const,
			message: "every error of `login` is handled",
			location: "errors.fa",
			help: "`when` is exhaustive: forget a case and it doesn't compile",
		},
	},
	{
		name: "requirements.fa",
		pitch: "Context flows down the calls, checked at compile time.",
		code: `type Logger = { prefix: String }
type Session = { user: String }

-- a function declares the context it needs, like parameters
function save = (item: String) requires logger: Logger, session: Session => {
	console.log("{logger.prefix} {session.user} saved {item}")
}

-- a one-line function infers its requirements
function checkout = () => save("the cart")

-- provide a value once: every call below receives it
provide Logger = { prefix = "[shop]" }
provide Session = { user = "Ana" }
checkout() -- [shop] Ana saved the cart

do {
	provide Session = { user = "Bao" } -- overrides the session in this block only
	checkout()                         -- [shop] Bao saved the cart
}`,
		diagnostic: {
			kind: "success" as const,
			message: "`checkout` receives `Logger` and `Session` from its callers",
			location: "requirements.fa",
			help: "a missing `provide` is a compile error, never a runtime one",
		},
	},
	{
		name: "relations.fa",
		pitch: "Both sides of a link stay in sync.",
		code: `mutable people: Pool<Person> = []

type Person = {
	name: String
	bestFriend: (Person in people)?
	bestFriendOf: Pool<people->bestFriend>
}

use ana = people.add({ name = "Ana" })
use bao = people.add({ name = "Bao" })

ana.bestFriend = bao -- \`bao.bestFriendOf\` now contains Ana
people.delete(bao) -- \`ana.bestFriend\` becomes \`none\``,
		diagnostic: {
			kind: "success" as const,
			message: "both sides of `bestFriend` are kept in sync",
			location: "relations.fa",
			help: "no weak pointer, no dangling reference, no garbage collector",
		},
	},
	{
		name: "reactivity.fa",
		pitch: "Derived values never go stale.",
		code: `state count = 0
derived doubled = count * 2

watch {
	console.log("{count} × 2 = {doubled}")
}

count += 1 -- logs "1 × 2 = 2"`,
		diagnostic: {
			kind: "success" as const,
			message: "`watch` runs again when `count` or `doubled` changes",
			location: "reactivity.fa",
			help: "reactivity is part of the language: no framework, no hooks",
		},
	},
	{
		name: "concurrency.fa",
		pitch: "Run calls at once, await when needed.",
		code: `async function loadDashboard = (user: User): Dashboard throws HttpError => {
	let orders = start fetchOrders(user.id)
	let messages = start fetchMessages(user.id)

	Dashboard {
		orders = try await orders
		messages = try await messages
	}
}`,
		diagnostic: {
			kind: "success" as const,
			message: "both requests run at the same time",
			location: "concurrency.fa",
			help: "runs on the event loop in JavaScript, and on Fa's own executor natively",
		},
	},
	{
		name: "colorless.fa",
		pitch: "One function, called blocking, awaited or started.",
		code: `use { sleep } = std.time

-- \`async\` means "may wait", not "must be awaited"
async function double = (value: Integer): Integer => {
	await sleep(100)
	value * 2
}

-- a plain function calls it: it blocks, and stays plain
function sum = (): Integer => double(1) + double(2)

let blocked = sum() -- blocks the thread until both are done
let awaited = await double(3) -- other tasks run meanwhile
let task = start double(4) -- runs in the background

console.log(blocked, awaited, await task) -- 6 6 8`,
		diagnostic: {
			kind: "success" as const,
			message: "`double` is called blocking, awaited and started",
			location: "colorless.fa",
			help: "no colored functions: each caller decides how to call it",
		},
	},
	{
		name: "columnar.fa",
		pitch: "Struct of arrays: a system streams only the fields it reads.",
		code: `type Particle = { x: Float, y: Float, speed: Float, sprite: String, name: String }

-- stored by column: [x x x …] [y y y …] [speed speed …] [sprite …] [name …]
mutable particles: Columnar<Particle> = []

for index in 0..100_000 {
	particles.add({
		x = 0.0
		y = 0.0
		speed = 2.0
		sprite = "spark.png"
		name = "spark"
	})
}

-- fast iteration, ideal for game systems (ECS):
-- only the \`y\` and \`speed\` columns are read
for { y, speed } in particles {
	y += speed
}`,
		diagnostic: {
			kind: "success" as const,
			message: "the loop reads 2 of the 5 columns of `particles`",
			location: "columnar.fa",
			help: "contiguous columns fill the CPU cache with useful data only, and the loop is vectorized",
		},
	},
];

export const signature = `function checkout = (cart: Cart): Receipt throws PaymentError requires payments: Payments mutates cart => {
	let receipt = try payments.charge(cart.total)
	cart.paid = true
	receipt
}`;

/** The parts of the signature above, and what each one means at the call site. */
export const signatureParts = [
	{
		kind: "returns",
		label: "Returns",
		source: ": Receipt",
		title: "What it gives back",
		text: "The return type. Inferred when the body is a single expression, declared when it is a block, so a signature never hides anything.",
		call: `let receipt = try checkout(cart) -- type: Receipt`,
	},
	{
		kind: "throws",
		label: "Throws",
		source: "throws PaymentError",
		title: "How it can fail",
		text: "Every error is a typed value. The caller propagates it with try, or handles it with catch: forgetting both does not compile.",
		call: `checkout(cart) catch error => notify(error)`,
	},
	{
		kind: "requires",
		label: "Requires",
		source: "requires payments: Payments",
		title: "What it needs to run",
		text: "Services and context, matched by type and provided by a caller up the chain. A missing requirement is a compile error, never a runtime one.",
		call: `provide Payments = stripePayments(apiKey)

let receipt = try checkout(cart)`,
	},
	{
		kind: "mutates",
		label: "Mutates",
		source: "mutates cart",
		title: "What it changes",
		text: "Mutations are part of the contract. Only a mutable value can be passed, and the compiler knows which references stay valid after the call.",
		call: `mutable cart = Cart { total = 42, paid = false }

let receipt = try checkout(cart)
assert cart.paid`,
	},
] as const;

export const features = {
	errors: `let user = try getUser(id)
let name = loadName() catch error => "Anonymous"`,
	requirements: `provide Database = postgres(url)

let user = try getUser("42")`,
	words: `if user is none or user.age < 18 {
	return
}`,
	reactivity: `state count = 0
derived doubled = count * 2`,
	parallel: `for parallel image in images {
	image.thumbnail = image.resize(256)
}`,
	compileTime: `@if std.build.target is "web" {
	console.log("Hello from the browser")
}`,
	tests: `test "clamps to the range" {
	assert clamp(12, 0, 10) == 10
}`,
	integers: `let age: Integer<min = 0> = 42
let days = age * 365 -- range tracked`,
};

export const memory = {
	invalidation: `mutable persons: Array<Person> = [ana, bao]

use someone = persons[1] -- type: \`Person in persons\`
persons.push({ name = "Cleo" }) -- may move every element

console.log(someone.name)`,
	invalidationErrorLine: 6,
	precise: `use first = persons[0]
first.age += 1 -- an Integer owns nothing: no invalidation
persons.pop() -- invalidates the last element only

console.log(first.name) -- fine`,
};

export const agentLoop = {
	before: `function main = () => {
	greet()
}`,
	after: `function main = () => {
	provide Session = { user = currentUser }
	provide Logger = consoleLogger

	greet()
}`,
};
