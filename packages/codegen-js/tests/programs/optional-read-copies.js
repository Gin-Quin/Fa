function change(user) {
	const direct = user === undefined ? undefined : {...user.home};
	const $2 = user?.home;
	const later = $2 && {...$2};
	if (user === undefined) {
		console.log(direct === undefined ? "none" : `{ zip = ${direct.zip} }`, later === undefined ? "none" : `{ zip = ${later.zip} }`);
	} else {
		direct.zip = 2;
		later.zip = 3;
		console.log(user.home.zip, direct.zip, later.zip);
	}
}

const home = {zip: 1};
const user = {home};
change(user);
change(undefined);
