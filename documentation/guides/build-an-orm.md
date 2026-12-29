# Building an ORM with type reflection

:::note
The compile-time parts of this guide work today. The database itself needs [foreign code](/advanced/foreign-code), which is planned. For a project you can run today, see [Build your application](/guides/build-your-application).
:::

This guide builds a small ORM: it turns your Fa types into SQL tables and queries. The SQL is written by the compiler, from the types themselves, so the program contains only constant strings. It shows [metaprogramming](/advanced/metaprogramming) and [types at runtime](/types/types-at-runtime) at work, and it goes with the article [What TypeScript can't do, but Fa can](/articles/what-typescript-cant-do-but-fa-can).

## Why reflection

A TypeScript type doesn't exist at runtime, so a library can't read it. This is why TypeScript ORMs ask you to describe your tables in another way: as values (Drizzle), with decorators that store metadata at runtime (TypeORM), or in another language followed by a generator (Prisma). And the SQL of a query is built at runtime, each time the query runs.

In Fa, `@typeToSchema` turns any type into an ordinary value at compile time: its name, its fields, their types and their defaults. So you write your type the normal way:

```fa
type User = {
	id: Integer
	name: String
	isAdmin: Boolean
}
```

## Reading the fields of a type

`@typeToSchema(User)` gives a [`Schema`](/types/types-at-runtime#the-schema-type): a `Schema.Named` whose definition is a `Schema.Object`, which lists the fields. The ORM only needs the fields, and refuses anything that is not an object type:

```fa
type OrmError = Errors {
	Unsupported = { message: String }
}

function fieldsOf = (schema: Schema): Array<SchemaProperty>
	throws OrmError
=> when schema is {
	Schema.Named as { definition } => try fieldsOf(definition)
	Schema.Object as { properties } => copy properties
	else => throw OrmError.Unsupported {
		message = "A table must be an object type"
	}
}
```

Each field becomes a column. Its type comes from the schema of the field:

```fa
function columnType = (field: SchemaProperty): String
	throws OrmError
=> when field.definition is {
	Schema.Integer => "INTEGER"
	Schema.Float => "REAL"
	Schema.String => "TEXT"
	Schema.Boolean => "BOOLEAN"
	else => throw OrmError.Unsupported {
		message = "The field `{field.name}` can't be stored in a column"
	}
}
```

## Writing the SQL

Two ordinary functions build the queries, as strings:

```fa
function createTable = (table: String, schema: Schema): String
	throws OrmError
=> {
	let fields = try fieldsOf(schema)
	let columns = try fields.map(
		(field) => try "{field.name} {columnType(field)}"
	)
	"CREATE TABLE {table} ({columns.join(", ")})"
}

function insertQuery = (table: String, schema: Schema): String
	throws OrmError
=> {
	let names = try fieldsOf(schema).map((field) => field.name)
	let values = names.map((name) => ":{name}")
	"INSERT INTO {table} ({names.join(", ")}) VALUES ({values.join(", ")})"
}
```

Nothing here is specific to compile time: these functions could run at runtime too. What makes the difference is where they are called.

## Calling them at compile time

A call prefixed with `@` runs while compiling, and a `static` value exists only at compile time. The generic `insert` builds its query for the type of the row it receives:

```fa
function insert = <Row>(database: Database, row: Row) => {
	static query = @insertQuery(@typeToString(Row), @typeToSchema(Row))
	database.run(query, row)
}

static createUsers = @createTable("User", @typeToSchema(User))

let ada = User {
	id = 1
	name = "Ada"
	isAdmin = true
}

database.run(createUsers)
insert(database, ada)
```

`Database` stands for the driver of your database: any type with a `run` method that takes a query and the values of its `:name` parameters.

Here is what reaches JavaScript: two constant strings, and no schema at all.

```js
database.run("CREATE TABLE User (id INTEGER, name TEXT, isAdmin BOOLEAN)");
database.run(
	"INSERT INTO User (id, name, isAdmin) VALUES (:id, :name, :isAdmin)",
	ada,
);
```

## Mistakes are compile errors

A function called at compile time may throw: the error becomes a compile error at the `@` call. Add a field the ORM can't store:

```fa
type User = {
	id: Integer
	name: String
	isAdmin: Boolean
	tags: Array<String>
}
```

and the build stops with `The field tags can't be stored in a column`, before any query reaches the database.

## Going further

The same functions can grow with your needs, and they all run at compile time:

- **Optional fields**: a field of type `String?` is a `Schema.Union` of `Schema.String` and `Schema.None`. Map it to a nullable column, and the other ones to `NOT NULL`.
- **Indexes**: a generic parameter can be a set of keys of the row type, `<Row, indexes: Keys<Row>>`, and `@for` writes one `CREATE INDEX` per key. See [constraints that use earlier parameters](/types/generics#constraints-that-use-earlier-parameters).
- **Column names**: a [type function](/types/type-functions#type-functions-with-logic) can rename the fields of a schema, and turn it back into a type with `TypeFromSchema`, to type the rows of a database that uses `snake_case` columns.
- **Other outputs**: the same schema gives JSON validators, forms or API clients, generated from your types, with no generator to run.
